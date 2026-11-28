// SPDX-License-Identifier: AGPL-3.0-or-later
//! CSV files of link imports and the times in them: never a panic, what is
//! read writes back to the same records, anything the exporter writes
//! reads back exactly as it was, and a time that is read is written back
//! as the same time.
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
    if let Some(at) = hywarp_links::parse_utc(text) {
        assert_eq!(hywarp_links::parse_utc(&hywarp_links::utc_label(at)), Some(at));
    }
});
