//! The record protocol's shared test vectors, read by the Rust reader. The Launcher window's
//! TypeScript reader reads the same file, so the two cannot drift apart unnoticed.

use serde_json::Value;
use ya_line::records::{Line, Record, parse_line};

fn vectors() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vectors/records.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn every_record_vector_reads_as_given() {
    for case in vectors()["records"].as_array().unwrap() {
        let line = case["line"].as_str().unwrap();
        let Line::Record(record) = parse_line(line) else {
            panic!("{line:?} should be a record");
        };
        assert_eq!(record.kind(), case["kind"].as_str().unwrap(), "{line:?}");
        let fields: Vec<(String, String)> = case["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f[0].as_str().unwrap().to_owned(),
                    f[1].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(record.fields(), fields.as_slice(), "{line:?}");
    }
}

#[test]
fn every_record_vector_survives_writing_and_reading_again() {
    for case in vectors()["records"].as_array().unwrap() {
        let Line::Record(record) = parse_line(case["line"].as_str().unwrap()) else {
            panic!("not a record");
        };
        let written = record.to_line();
        assert_eq!(
            Record::parse(&written).as_ref(),
            Some(&record),
            "{written:?}"
        );
    }
}

#[test]
fn every_text_vector_reads_as_text() {
    for case in vectors()["text"].as_array().unwrap() {
        let line = case.as_str().unwrap();
        assert_eq!(parse_line(line), Line::Text(line.to_owned()), "{line:?}");
    }
}
