// SPDX-License-Identifier: AGPL-3.0-or-later

//! CSV as RFC 4180 has it, for exporting and importing a workspace's links
//! (docs/adr/0018-csv-import-export.md): fields separated by commas,
//! records by CRLF (LF, and a lone CR, are read too), a field quoted when
//! it holds a comma, a quote or a line break, and a quote inside a quoted
//! field doubled. A leading byte order mark is skipped.
//!
//! A cell a spreadsheet would run as a formula is written with a `'` in
//! front, and that `'` is taken off again when read, so what is written
//! reads back exactly.

/// First characters that make a spreadsheet run a cell as a formula, or
/// that hide what follows (OWASP's CSV injection advice).
pub const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// The mark put in front of a cell that would run as a formula.
const GUARD: char = '\'';

/// Whether a written cell gets [`GUARD`] in front: one that would run as a
/// formula, and one that starts with the guard already, so reading takes
/// off exactly what writing put on.
fn guarded(field: &str) -> bool {
    field
        .chars()
        .next()
        .is_some_and(|c| c == GUARD || FORMULA_STARTS.contains(&c))
}

/// Appends one record to `out`, guarded, quoted where needed, and ended
/// with CRLF. A record of one empty field is written as `""`, so it is not
/// read as a blank line, and a field starting with a byte order mark is
/// quoted, so the mark is not skipped as the file's. A record needs at
/// least one field: none is a blank line.
pub fn write_record(out: &mut String, fields: &[&str]) {
    let lone = fields.len() == 1;
    for (n, field) in fields.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        let quote = (lone && field.is_empty())
            || field.contains([',', '"', '\r', '\n'])
            || field.starts_with('\u{feff}');
        if quote {
            out.push('"');
        }
        if guarded(field) {
            out.push(GUARD);
        }
        for c in field.chars() {
            if c == '"' {
                out.push('"');
            }
            out.push(c);
        }
        if quote {
            out.push('"');
        }
    }
    out.push_str("\r\n");
}

/// A record read, with the row it starts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// 1 for the first row; blank rows count, so this is the row a
    /// spreadsheet shows unless a quoted field spans lines.
    pub row: usize,
    /// Its fields, the guard taken off.
    pub fields: Vec<String>,
}

/// Why a text is not CSV this reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CsvError {
    /// More records than the caller allows.
    TooManyRecords,
    /// Not well formed at `row`.
    Malformed {
        /// The row the problem is on.
        row: usize,
        /// What is wrong, for people.
        message: &'static str,
    },
}

/// A field as read, the guard taken off.
fn unguarded(field: String) -> String {
    match field.strip_prefix(GUARD) {
        Some(rest) if guarded(rest) => rest.to_string(),
        _ => field,
    }
}

/// The records of `text`, at most `max_records` of them; blank rows are
/// skipped.
pub fn parse(text: &str, max_records: usize) -> Result<Vec<Record>, CsvError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    // Whether the current field was quoted, so `""` is a field, not
    // nothing.
    let mut quoted = false;
    let mut row = 1;
    let mut start = 1;
    let mut chars = text.chars().peekable();
    loop {
        let c = chars.next();
        match c {
            Some('"') if field.is_empty() && !quoted => {
                quoted = true;
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                            field.push('"');
                        }
                        Some('"') => break,
                        Some(c) => {
                            if c == '\n' || (c == '\r' && chars.peek() != Some(&'\n')) {
                                row += 1;
                            }
                            field.push(c);
                        }
                        None => {
                            return Err(CsvError::Malformed {
                                row: start,
                                message: "A quoted field is not closed.",
                            });
                        }
                    }
                }
                if !matches!(chars.peek(), None | Some(',' | '\r' | '\n')) {
                    return Err(CsvError::Malformed {
                        row,
                        message: "A closing quote must end its field.",
                    });
                }
            }
            Some('"') => {
                return Err(CsvError::Malformed {
                    row,
                    message: "A quote inside a field needs the whole field in quotes.",
                });
            }
            Some(',') => {
                fields.push(unguarded(std::mem::take(&mut field)));
                quoted = false;
            }
            Some('\r' | '\n') | None => {
                if c == Some('\r') && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                let blank = fields.is_empty() && field.is_empty() && !quoted;
                if !blank {
                    if records.len() == max_records {
                        return Err(CsvError::TooManyRecords);
                    }
                    fields.push(unguarded(std::mem::take(&mut field)));
                    records.push(Record {
                        row: start,
                        fields: std::mem::take(&mut fields),
                    });
                    quoted = false;
                }
                if c.is_none() {
                    return Ok(records);
                }
                row += 1;
                start = row;
            }
            Some(c) => field.push(c),
        }
    }
}

/// A link's tags as one cell: one name per line. Tag names hold no
/// control characters ([`check_tag`](crate::check_tag)), so no name can
/// hold the separator, while commas, semicolons and quotes stay theirs.
pub fn tags_cell(names: &[String]) -> String {
    names.join("\n")
}

/// The tag names in a cell, one per line, with LF, CRLF or a lone CR
/// between them; blank lines are skipped. The names still need
/// [`check_tags`](crate::check_tags).
pub fn cell_tags(cell: &str) -> Vec<String> {
    cell.split(['\r', '\n'])
        .filter(|name| !name.trim().is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests;
