//! The record protocol: the one format in which every command reports.
//!
//! A record is one line: `@@` and a kind, then `key=value` fields separated by spaces. A value
//! that is empty or contains whitespace, a quote, a backslash or a control character is written
//! between double quotes with backslash escapes. Any line that does not parse as a record is text
//! for a person. The same lines travel on standard output, over the Supervisor's control socket
//! and into the session log. `docs/records.md` describes the format for readers outside Rust.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The marker that starts every record line.
pub const MARKER: &str = "@@";

/// Kinds of record with a fixed meaning across all commands.
pub mod kind {
    /// The current truth about something; readers merge these.
    pub const STATUS: &str = "status";
    /// How far a long step has come.
    pub const PROGRESS: &str = "progress";
    /// A failure, carrying an error code from the registry.
    pub const ERROR: &str = "error";
}

/// One parsed line of output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// A record.
    Record(Record),
    /// Anything else: text for a person.
    Text(String),
}

/// Parses one line. Lines that are not well-formed records are text.
pub fn parse_line(line: &str) -> Line {
    match Record::parse(line) {
        Some(record) => Line::Record(record),
        None => Line::Text(trim_newline(line).to_owned()),
    }
}

/// One record: a kind and its fields, in the order they were written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    kind: String,
    fields: Vec<(String, String)>,
}

impl Record {
    /// A record of the given kind with no fields.
    ///
    /// # Panics
    /// When `kind` is not a valid kind name; kinds are fixed in the code.
    pub fn new(kind: &str) -> Self {
        assert!(is_valid_kind(kind), "invalid record kind {kind:?}");
        Self {
            kind: kind.to_owned(),
            fields: Vec::new(),
        }
    }

    /// Adds a field and returns the record.
    #[must_use]
    pub fn field(mut self, key: &str, value: impl AsRef<str>) -> Self {
        self.push(key, value);
        self
    }

    /// Adds a field.
    ///
    /// # Panics
    /// When `key` is not a valid key name; keys are fixed in the code.
    pub fn push(&mut self, key: &str, value: impl AsRef<str>) {
        assert!(is_valid_key(key), "invalid record key {key:?}");
        self.fields
            .push((key.to_owned(), value.as_ref().to_owned()));
    }

    /// Sets a field: the value of the first one with `key` when there is one, else a new field
    /// at the end.
    ///
    /// # Panics
    /// When `key` is not a valid key name; keys are fixed in the code.
    pub fn set(&mut self, key: &str, value: impl AsRef<str>) {
        match self.fields.iter_mut().find(|(k, _)| k == key) {
            Some((_, v)) => value.as_ref().clone_into(v),
            None => self.push(key, value),
        }
    }

    /// Removes every field with `key` and returns the record.
    #[must_use]
    pub fn without(mut self, key: &str) -> Self {
        self.fields.retain(|(k, _)| k != key);
        self
    }

    /// The record's kind.
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// Whether the record is of the given kind.
    pub fn is(&self, kind: &str) -> bool {
        self.kind == kind
    }

    /// All fields in the order they were written.
    pub fn fields(&self) -> &[(String, String)] {
        &self.fields
    }

    /// The value of a field. When a key repeats, the last one wins.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// The record as one line, without a line break.
    pub fn to_line(&self) -> String {
        let mut line = String::with_capacity(16 + self.fields.len() * 16);
        line.push_str(MARKER);
        line.push_str(&self.kind);
        for (key, value) in &self.fields {
            line.push(' ');
            line.push_str(key);
            line.push('=');
            write_value(&mut line, value);
        }
        line
    }

    /// Parses a record line. Returns `None` when the line is not a well-formed record.
    pub fn parse(line: &str) -> Option<Self> {
        let rest = trim_newline(line).strip_prefix(MARKER)?;
        let (kind, mut rest) = rest.split_at(rest.find(' ').unwrap_or(rest.len()));
        if !is_valid_kind(kind) {
            return None;
        }
        let mut fields = Vec::new();
        loop {
            rest = rest.trim_start_matches(' ');
            if rest.is_empty() {
                break;
            }
            let eq = rest.find('=')?;
            let key = &rest[..eq];
            if !is_valid_key(key) {
                return None;
            }
            let (value, after) = read_value(&rest[eq + 1..])?;
            if !(after.is_empty() || after.starts_with(' ')) {
                return None;
            }
            fields.push((key.to_owned(), value));
            rest = after;
        }
        Some(Self {
            kind: kind.to_owned(),
            fields,
        })
    }
}

impl std::fmt::Display for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_line())
    }
}

/// Whether `kind` can name a record kind: a lowercase letter, then letters, digits and dashes.
pub fn is_valid_kind(kind: &str) -> bool {
    let mut chars = kind.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '-'))
}

/// Whether `key` can name a field: a lowercase letter or digit, then letters, digits, `.`, `_`
/// and `-`.
pub fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some('a'..='z' | '0'..='9'))
        && chars.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '.' | '_' | '-'))
}

fn trim_newline(line: &str) -> &str {
    let line = line.strip_suffix('\n').unwrap_or(line);
    line.strip_suffix('\r').unwrap_or(line)
}

fn needs_quotes(value: &str) -> bool {
    value.is_empty()
        || value
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\')
}

fn write_value(out: &mut String, value: &str) {
    if !needs_quotes(value) {
        out.push_str(value);
        return;
    }
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Reads one value from the start of `input` and returns it with the rest of the input.
fn read_value(input: &str) -> Option<(String, &str)> {
    let Some(quoted) = input.strip_prefix('"') else {
        let end = input.find(' ').unwrap_or(input.len());
        let bare = &input[..end];
        if bare.contains(['"', '\\']) {
            return None;
        }
        return Some((bare.to_owned(), &input[end..]));
    };
    let mut value = String::new();
    let mut chars = quoted.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((value, &quoted[i + 1..])),
            '\\' => match chars.next()?.1 {
                '"' => value.push('"'),
                '\\' => value.push('\\'),
                'n' => value.push('\n'),
                'r' => value.push('\r'),
                't' => value.push('\t'),
                'u' => {
                    if chars.next()?.1 != '{' {
                        return None;
                    }
                    let mut hex = String::new();
                    loop {
                        match chars.next()?.1 {
                            '}' => break,
                            d if d.is_ascii_hexdigit() && hex.len() < 6 => hex.push(d),
                            _ => return None,
                        }
                    }
                    value.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                _ => return None,
            },
            c => value.push(c),
        }
    }
    None
}

/// What a reader knows after the status records it has seen so far.
///
/// Rules: every key of a status record is kept, including keys this reader does not know; a
/// later value replaces an earlier one; `reason` qualifies the state it arrives with, so a status
/// record without `reason` clears the one before it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StatusView {
    values: BTreeMap<String, String>,
}

impl StatusView {
    /// Merges a record. Returns whether it was a status record.
    pub fn apply(&mut self, record: &Record) -> bool {
        if !record.is(kind::STATUS) {
            return false;
        }
        if record.get("reason").is_none() {
            self.values.remove("reason");
        }
        for (key, value) in record.fields() {
            self.values.insert(key.clone(), value.clone());
        }
        true
    }

    /// The current value of a key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Every key and its current value, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// The view as one status record, keys in order.
    pub fn to_record(&self) -> Record {
        let mut record = Record::new(kind::STATUS);
        for (key, value) in self.iter() {
            record.push(key, value);
        }
        record
    }
}

/// How far a step has come. Without numbers, progress is indeterminate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// The step's stable name.
    pub step: String,
    /// Units done so far, when known.
    pub done: Option<u64>,
    /// Units in total, when known.
    pub total: Option<u64>,
}

impl Progress {
    /// Reads a progress record. Returns `None` for other kinds or without a step.
    pub fn from_record(record: &Record) -> Option<Self> {
        if !record.is(kind::PROGRESS) {
            return None;
        }
        Some(Self {
            step: record.get("step")?.to_owned(),
            done: record.get("done").and_then(|v| v.parse().ok()),
            total: record.get("total").and_then(|v| v.parse().ok()),
        })
    }

    /// The progress as a record.
    pub fn to_record(&self) -> Record {
        let mut record = Record::new(kind::PROGRESS).field("step", &self.step);
        if let Some(done) = self.done {
            record.push("done", done.to_string());
        }
        if let Some(total) = self.total {
            record.push("total", total.to_string());
        }
        record
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(line: &str) -> Record {
        match parse_line(line) {
            Line::Record(r) => r,
            Line::Text(t) => panic!("expected a record, got text {t:?}"),
        }
    }

    #[test]
    fn writes_and_reads_a_status_record() {
        let r = Record::new("status")
            .field("state", "not-installed")
            .field("environment", "default");
        assert_eq!(
            r.to_line(),
            "@@status state=not-installed environment=default"
        );
        assert_eq!(record(&r.to_line()), r);
    }

    #[test]
    fn a_field_set_again_keeps_its_place_and_a_new_one_goes_last() {
        let mut r = Record::new("status")
            .field("state", "running")
            .field("a", "1");
        r.set("state", "stopped");
        r.set("b", "2");
        assert_eq!(r.to_line(), "@@status state=stopped a=1 b=2");
    }

    #[test]
    fn values_that_need_care_survive_a_round_trip() {
        let awkward = [
            "",
            "two words",
            "say \"hi\"",
            r"C:\users\x",
            "line\nbreak",
            "tab\there",
            "a=b=c",
            "\u{65e5}\u{672c}\u{8a9e} \u{30c6}\u{30ad}\u{30b9}\u{30c8}",
            "\u{5168}\u{89d2}\u{3000}space",
            "bell\u{7}",
            "trailing ",
        ];
        for value in awkward {
            let r = Record::new("status")
                .field("reason", value)
                .field("next", "1");
            let back = record(&r.to_line());
            assert_eq!(back.get("reason"), Some(value), "value {value:?}");
            assert_eq!(back.get("next"), Some("1"));
            assert!(!r.to_line().contains('\n'));
        }
    }

    #[test]
    fn writes_and_reads_progress_records() {
        let p = Progress {
            step: "runtime".into(),
            done: Some(10),
            total: Some(200),
        };
        assert_eq!(
            p.to_record().to_line(),
            "@@progress step=runtime done=10 total=200"
        );
        assert_eq!(
            Progress::from_record(&record("@@progress step=runtime done=10 total=200")),
            Some(p)
        );
        let indeterminate = Progress::from_record(&record("@@progress step=prefix")).unwrap();
        assert_eq!((indeterminate.done, indeterminate.total), (None, None));
        assert_eq!(Progress::from_record(&record("@@progress done=1")), None);
        assert_eq!(Progress::from_record(&record("@@status step=x")), None);
    }

    #[test]
    fn lines_that_are_not_records_are_text() {
        for line in [
            "hello",
            "",
            "@@",
            "@@ status a=b",
            "@@Status a=b",
            "@@status a",
            "@@status =b",
            "@@status A=b",
            "@@status a=\"unterminated",
            "@@status a=\"x\"y",
            "@@status a=b\"c",
            "@@status a=\"bad \\q escape\"",
            " @@status a=b",
        ] {
            assert_eq!(parse_line(line), Line::Text(line.into()), "line {line:?}");
        }
    }

    #[test]
    fn a_record_without_fields_is_a_record() {
        assert_eq!(record("@@status").fields(), &[]);
        assert_eq!(record("@@status\n").kind(), "status");
    }

    #[test]
    fn the_status_view_keeps_keys_it_does_not_know() {
        let mut view = StatusView::default();
        view.apply(&record("@@status state=running from-the-future=42"));
        assert_eq!(view.get("from-the-future"), Some("42"));
        view.apply(&record("@@status state=stopped"));
        assert_eq!(view.get("from-the-future"), Some("42"));
        assert_eq!(view.get("state"), Some("stopped"));
    }

    #[test]
    fn a_reason_is_cleared_by_the_next_state_without_one() {
        let mut view = StatusView::default();
        view.apply(&record("@@status session=stopped reason=crashed"));
        assert_eq!(view.get("reason"), Some("crashed"));
        view.apply(&record(
            "@@status session=stopped reason=\"killed by user\"",
        ));
        assert_eq!(view.get("reason"), Some("killed by user"));
        view.apply(&record("@@status session=running"));
        assert_eq!(view.get("reason"), None);
    }

    #[test]
    fn the_status_view_ignores_other_kinds() {
        let mut view = StatusView::default();
        assert!(!view.apply(&record("@@progress step=x reason=y")));
        assert_eq!(view.get("step"), None);
    }

    #[test]
    fn a_repeated_key_takes_its_last_value() {
        assert_eq!(record("@@status a=1 a=2").get("a"), Some("2"));
    }

    #[test]
    #[should_panic(expected = "invalid record key")]
    fn keys_are_checked_when_written() {
        let _ = Record::new("status").field("Bad Key", "x");
    }
}
