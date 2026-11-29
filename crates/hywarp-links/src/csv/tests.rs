// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn written(records: &[&[&str]]) -> String {
    let mut out = String::new();
    for record in records {
        write_record(&mut out, record);
    }
    out
}

fn fields(text: &str) -> Vec<Vec<String>> {
    parse(text, 100)
        .unwrap()
        .into_iter()
        .map(|record| record.fields)
        .collect()
}

#[test]
fn records_are_written_as_rfc_4180_has_them() {
    assert_eq!(written(&[&["a", "b c", ""]]), "a,b c,\r\n");
    assert_eq!(
        written(&[&["a,b", "say \"hi\"", "two\nlines", "cr\rhere"]]),
        "\"a,b\",\"say \"\"hi\"\"\",\"two\nlines\",\"cr\rhere\"\r\n"
    );
    // A lone empty field is quoted, so it is not a blank line; one among
    // others is not.
    assert_eq!(written(&[&[""]]), "\"\"\r\n");
    assert_eq!(written(&[&["", ""]]), ",\r\n");
    // A byte order mark at a field's start is quoted, so it is not taken
    // for the file's.
    assert_eq!(written(&[&["\u{feff}x"]]), "\"\u{feff}x\"\r\n");
    assert_eq!(written(&[&["x\u{feff}"]]), "x\u{feff}\r\n");
}

#[test]
fn formulas_are_guarded() {
    for (field, out) in [
        ("=1+1", "'=1+1\r\n"),
        ("+1", "'+1\r\n"),
        ("-1", "'-1\r\n"),
        ("@SUM(A1)", "'@SUM(A1)\r\n"),
        ("\tx", "'\tx\r\n"),
        ("\rx", "\"'\rx\"\r\n"),
        ("'quoted", "''quoted\r\n"),
        ("a=1", "a=1\r\n"),
        ("", "\"\"\r\n"),
    ] {
        assert_eq!(written(&[&[field]]), out, "{field:?}");
    }
    // A formula with a quote in it is guarded inside its quotes.
    assert_eq!(written(&[&["=\"x\""]]), "\"'=\"\"x\"\"\"\r\n");
}

#[test]
fn guards_come_off_when_read() {
    assert_eq!(
        fields("'=1,'+1,'-1,'@x,'\tx,\"'\rx\",''q,'q,',x'\n"),
        [["=1", "+1", "-1", "@x", "\tx", "\rx", "'q", "'q", "'", "x'"]]
    );
}

#[test]
fn records_are_read() {
    assert_eq!(fields(""), Vec::<Vec<String>>::new());
    assert_eq!(fields("a,b\r\nc,d\r\n"), [["a", "b"], ["c", "d"]]);
    // LF and a lone CR end records too; the last needs no line end.
    assert_eq!(fields("a\nb\rc"), [["a"], ["b"], ["c"]]);
    // Quoted fields hold commas, line breaks and doubled quotes; empty
    // fields are kept.
    assert_eq!(
        fields("\"a,b\",\"x\"\"y\"\"\",\"1\r\n2\",,\"\"\n"),
        [["a,b", "x\"y\"", "1\r\n2", "", ""]]
    );
    assert_eq!(fields("\"\"\n,\n"), [vec![""], vec!["", ""]]);
    // Spaces are data.
    assert_eq!(fields(" a , b "), [[" a ", " b "]]);
    // A byte order mark at the start is skipped, anywhere else it is data.
    assert_eq!(fields("\u{feff}a,\u{feff}b"), [["a", "\u{feff}b"]]);
    // Blank lines are skipped but counted.
    let records = parse("a\r\n\r\n\nb\n\"x\ny\"\r\nc\r\r\nd", 10).unwrap();
    let rows: Vec<usize> = records.iter().map(|record| record.row).collect();
    assert_eq!(rows, [1, 4, 5, 7, 9]);
    assert_eq!(records.last().unwrap().fields, ["d"]);
    let rows: Vec<usize> = parse("\"a\rb\",\"c\r\nd\"\ne", 10)
        .unwrap()
        .iter()
        .map(|record| record.row)
        .collect();
    assert_eq!(rows, [1, 4]);
    // A lone CR and a CRLF inside quotes are one line break each.
    for text in ["\"a\rb\"\nc", "\"a\r\nb\"\nc", "\"a\nb\"\nc"] {
        let rows: Vec<usize> = parse(text, 10)
            .unwrap()
            .iter()
            .map(|record| record.row)
            .collect();
        assert_eq!(rows, [1, 3], "{text:?}");
    }
}

#[test]
fn malformed_text_is_refused_with_its_row() {
    for (text, row, message) in [
        ("a\n\"open", 2, "A quoted field is not closed."),
        ("a\n\"open\nmore", 2, "A quoted field is not closed."),
        ("\"a\"b", 1, "A closing quote must end its field."),
        ("x\n\"a\nb\" c", 3, "A closing quote must end its field."),
        (
            "a\nb\"c",
            2,
            "A quote inside a field needs the whole field in quotes.",
        ),
        (
            "a, \"b\"",
            1,
            "A quote inside a field needs the whole field in quotes.",
        ),
        ("\"a\"\"", 1, "A quoted field is not closed."),
    ] {
        assert_eq!(
            parse(text, 10),
            Err(CsvError::Malformed { row, message }),
            "{text:?}"
        );
    }
}

#[test]
fn records_are_limited() {
    assert_eq!(parse("a\nb\n\n", 2).unwrap().len(), 2);
    assert_eq!(parse("a\nb\nc", 2), Err(CsvError::TooManyRecords));
    assert_eq!(parse("a", 0), Err(CsvError::TooManyRecords));
    assert_eq!(parse("\n\n", 0), Ok(Vec::new()));
}

#[test]
fn what_is_written_reads_back() {
    let records: &[&[&str]] = &[
        &["slug", "target_url", "title"],
        &["-x", "https://e.com/?a=1,2", "=HYPERLINK(\"evil\")"],
        &["'", "''", "'''="],
        &["", "\r", "\n"],
        &["\r\n", "\"", "\"\""],
        &[""],
        &["\u{feff}", "é ü 中", "\t"],
    ];
    let text = written(records);
    let back = fields(&text);
    assert_eq!(back, records);
}

#[test]
fn tags_are_one_name_per_line() {
    let names = ["Promo", "a, b; \"c\"", "'=x"].map(str::to_string);
    let cell = tags_cell(&names);
    assert_eq!(cell, "Promo\na, b; \"c\"\n'=x");
    assert_eq!(cell_tags(&cell), names);
    assert_eq!(tags_cell(&[]), "");
    assert!(cell_tags("").is_empty());
    // Any line break between names, and blank lines are skipped; the
    // names themselves are kept as written, for check_tags.
    assert_eq!(
        cell_tags("a\r\nb\rc\n\n \r\n d \n"),
        ["a", "b", "c", " d "].map(str::to_string)
    );
}
