// SPDX-License-Identifier: AGPL-3.0-or-later
//! CSV files of link imports and the times and tags in them: never a
//! panic, what is read writes back to the same records, anything the
//! exporter writes reads back exactly as it was, a time that is read is
//! written back as the same time, and the tags a cell names come back from
//! the cell the export writes for them.
#![no_main]

use hywarp_links::csv;
use libfuzzer_sys::fuzz_target;

/// `records` written as the export writes them, then read back.
fn written_and_read(records: &[Vec<&str>]) -> Vec<Vec<String>> {
    let mut out = String::new();
    for record in records {
        csv::write_record(&mut out, record);
    }
    let read = csv::parse(&out, records.len());
    assert!(read.is_ok(), "{out:?}: {read:?}");
    read.unwrap_or_default()
        .into_iter()
        .map(|record| record.fields)
        .collect()
}

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(read) = csv::parse(text, 64) {
        let records: Vec<Vec<&str>> = read
            .iter()
            .map(|record| record.fields.iter().map(String::as_str).collect())
            .collect();
        assert_eq!(written_and_read(&records), records);
    }
    // The input as fields of records, cut at two control characters.
    let records: Vec<Vec<&str>> = text
        .split('\u{1}')
        .map(|record| record.split('\u{2}').collect())
        .collect();
    assert_eq!(written_and_read(&records), records);
    // The input as a tags cell, and as names cut at a control character:
    // tags that pass come back from the cell the export writes for them,
    // in a whole file too.
    let cut: Vec<String> = text.split('\u{3}').map(str::to_string).collect();
    let read = csv::cell_tags(text);
    assert!(read.iter().all(|name| !name.contains(['\r', '\n'])));
    for names in [read, cut] {
        if let Ok(tags) = hywarp_links::check_tags(&names) {
            let cell = csv::tags_cell(&tags);
            assert_eq!(csv::cell_tags(&cell), tags);
            assert_eq!(
                written_and_read(&[vec![cell.as_str()]]),
                [vec![cell.clone()]]
            );
        }
    }
    if let Some(at) = hywarp_links::parse_utc(text) {
        assert_eq!(
            hywarp_links::parse_utc(&hywarp_links::utc_label(at)),
            Some(at)
        );
    }
});
