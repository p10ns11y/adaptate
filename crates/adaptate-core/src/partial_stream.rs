//! Single-pass iterative partial JSON feed with settling frontier (`open_path` / `tail_open`).
//!
//! Mirrors the semantics of `@adaptate/core/stream-incremental`:
//! - Each byte is decoded through [`Utf8Carry`] and scanned once.
//! - Open strings stream decoded characters incrementally (including UTF-16 surrogate pairs).
//! - Malformed strings and scalars glued to non-delimiters remain open on the frontier and
//!   never commit or settle.
//! - Explicit container stack avoids recursion for deeply nested documents.

use crate::json_scan::{JsonValue, ScanError};
use crate::utf8::{Utf8Carry, Utf8DecodeError};

/// Default maximum nesting depth for [`PartialFeed`].
pub const DEFAULT_PARTIAL_MAX_DEPTH: usize = 1024;

/// Segment along a JSON path: object key or array index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathSegment {
    Key(String),
    Index(usize),
}

/// Snapshot emitted after each [`PartialFeed::push`] or [`PartialFeed::finish`].
#[derive(Debug, Clone, PartialEq)]
pub struct PartialStep {
    pub value: Option<JsonValue>,
    pub complete: bool,
    pub open_path: Vec<PathSegment>,
    pub tail_open: bool,
    pub error: Option<ScanError>,
}

impl PartialStep {
    /// True when `path` exists in `value` and will not change in later steps
    /// (unless a later duplicate key overwrites an object member on that path).
    pub fn is_settled(&self, path: &[PathSegment]) -> bool {
        if self.error.is_some() {
            return false;
        }
        let Some(root) = &self.value else {
            return false;
        };
        if !has_path(root, path) {
            return false;
        }
        if self.complete {
            return true;
        }
        !path
            .iter()
            .enumerate()
            .all(|(index, segment)| self.open_path.get(index) == Some(segment))
    }
}

fn has_path(root: &JsonValue, path: &[PathSegment]) -> bool {
    let mut cursor = root;
    for segment in path {
        match (cursor, segment) {
            (JsonValue::Array(items), PathSegment::Index(index)) => {
                let Some(next) = items.get(*index) else {
                    return false;
                };
                cursor = next;
            }
            (JsonValue::Object(fields), PathSegment::Key(key)) => {
                let Some((_, next)) = fields.iter().find(|(field_key, _)| field_key == key) else {
                    return false;
                };
                cursor = next;
            }
            _ => return false,
        }
    }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FramePhase {
    Key,
    Colon,
    Value,
    Comma,
}

#[derive(Debug, Clone)]
enum Container {
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl Container {
    fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }

    fn into_json(self) -> JsonValue {
        match self {
            Self::Array(items) => JsonValue::Array(items),
            Self::Object(fields) => JsonValue::Object(fields),
        }
    }
}

#[derive(Debug, Clone)]
struct OpenFrame {
    items: Container,
    phase: FramePhase,
    current_key: Option<String>,
    link: PathSegment,
}

#[derive(Debug, Clone)]
struct OpenString {
    decoded: String,
    pending: String,
    high_surrogate: Option<u32>,
    broken: bool,
}

impl OpenString {
    fn new() -> Self {
        Self {
            decoded: String::new(),
            pending: String::new(),
            high_surrogate: None,
            broken: false,
        }
    }
}

enum StringOutcome {
    Open,
    Closed,
    Bad,
}

enum ScalarKind {
    Literal { length: usize, value: JsonValue },
    Number { length: usize, value: f64 },
}

impl ScalarKind {
    fn length(&self) -> usize {
        match self {
            Self::Literal { length, .. } | Self::Number { length, .. } => *length,
        }
    }

    fn is_numeric(&self) -> bool {
        matches!(self, Self::Number { .. })
    }

    fn to_json(&self) -> JsonValue {
        match self {
            Self::Literal { value, .. } => value.clone(),
            Self::Number { value, .. } => JsonValue::Number(*value),
        }
    }
}

/// Incremental strict-JSON feed tracking open containers and partial scalar tails.
#[derive(Debug, Clone)]
pub struct PartialFeed {
    carry: Utf8Carry,
    source: String,
    cursor: usize,
    max_depth: usize,
    frames: Vec<OpenFrame>,
    root_value: Option<JsonValue>,
    open_string: Option<OpenString>,
    holding_scalar: Option<JsonValue>,
    done: bool,
    sealed: bool,
    last_was_comma: bool,
    trailing_comma: bool,
    error: Option<ScanError>,
}

impl Default for PartialFeed {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialFeed {
    pub fn new() -> Self {
        Self::with_max_depth(DEFAULT_PARTIAL_MAX_DEPTH)
    }

    pub fn with_max_depth(max_depth: usize) -> Self {
        Self {
            carry: Utf8Carry::new(),
            source: String::new(),
            cursor: 0,
            max_depth,
            frames: Vec::new(),
            root_value: None,
            open_string: None,
            holding_scalar: None,
            done: false,
            sealed: false,
            last_was_comma: false,
            trailing_comma: false,
            error: None,
        }
    }

    pub fn push(&mut self, chunk: &[u8]) -> PartialStep {
        if self.error.is_some() {
            return self.build_step();
        }
        match self.carry.push_chunk(chunk) {
            Ok(text) => self.source.push_str(&text),
            Err(Utf8DecodeError::InvalidSequence) => {
                self.sealed = true;
                self.error = Some(ScanError::InvalidUtf8);
                return self.build_step();
            }
            Err(Utf8DecodeError::TruncatedSequence) => {
                self.sealed = true;
                self.error = Some(ScanError::TruncatedUtf8);
                return self.build_step();
            }
        }
        self.advance();
        self.build_step()
    }

    pub fn push_text(&mut self, text: &str) -> PartialStep {
        self.push(text.as_bytes())
    }

    pub fn finish(&mut self) -> PartialStep {
        if self.error.is_some() {
            return self.build_step();
        }
        if !self.carry.is_empty() {
            self.sealed = true;
            self.error = Some(ScanError::TruncatedUtf8);
            return self.build_step();
        }
        if !self.sealed && !self.trailing_comma && !self.done && self.frames.is_empty() {
            if let Some(held) = self.holding_scalar.clone() {
                let tail = self.source[self.cursor..].trim();
                if is_complete_root_scalar(tail) {
                    self.holding_scalar = None;
                    self.root_value = Some(held);
                    self.cursor = self.source.len();
                    self.done = true;
                }
            }
        }
        self.build_step()
    }

    pub fn is_complete(&self) -> bool {
        self.done
            && !self.sealed
            && !self.trailing_comma
            && self.error.is_none()
            && self.source[self.cursor..].trim().is_empty()
    }

    pub fn tail_open(&self) -> bool {
        self.partial_tail().is_some()
    }

    pub fn open_path(&self) -> Vec<PathSegment> {
        let mut path = Vec::with_capacity(self.frames.len());
        for frame in self.frames.iter().skip(1) {
            path.push(frame.link.clone());
        }
        if self.partial_tail().is_some() {
            if let Some(frame) = self.frames.last() {
                match &frame.items {
                    Container::Array(items) => path.push(PathSegment::Index(items.len())),
                    Container::Object(_) => {
                        if let Some(key) = &frame.current_key {
                            path.push(PathSegment::Key(key.clone()));
                        }
                    }
                }
            }
        }
        path
    }

    fn expects_value(&self) -> bool {
        if self.done {
            return false;
        }
        match self.frames.last() {
            None => true,
            Some(frame) => frame.phase == FramePhase::Value,
        }
    }

    fn partial_tail(&self) -> Option<JsonValue> {
        if !self.expects_value() {
            return None;
        }
        if let Some(open) = &self.open_string {
            return Some(JsonValue::String(open.decoded.clone()));
        }
        self.holding_scalar.clone()
    }

    fn advance(&mut self) {
        while self.cursor < self.source.len() && !self.sealed {
            if self.open_string.is_some() {
                let outcome = self.feed_open_string();
                match outcome {
                    StringOutcome::Open => break,
                    StringOutcome::Bad => {
                        self.sealed = true;
                        break;
                    }
                    StringOutcome::Closed => {
                        let value = self
                            .open_string
                            .take()
                            .map(|open| JsonValue::String(open.decoded))
                            .unwrap_or(JsonValue::Null);
                        if !self.accept_value(value, true) {
                            self.sealed = true;
                            break;
                        }
                        continue;
                    }
                }
            }

            let byte = self.source.as_bytes()[self.cursor];
            if matches!(byte, b' ' | b'\n' | b'\r' | b'\t') {
                self.cursor += 1;
                continue;
            }
            if byte == b'"' {
                self.open_string = Some(OpenString::new());
                self.cursor += 1;
                continue;
            }
            if matches!(byte, b'{' | b'}' | b'[' | b']' | b':' | b',') {
                if !self.accept_structural(byte) {
                    self.sealed = true;
                    break;
                }
                self.cursor += 1;
                continue;
            }

            let end = literal_end(&self.source, self.cursor);
            let literal = &self.source[self.cursor..end];
            let at_end = end == self.source.len();
            let Some(scalar) = read_scalar(literal) else {
                if !at_end || !is_scalar_prefix(literal) {
                    self.sealed = true;
                }
                break;
            };
            self.holding_scalar = Some(scalar.to_json());
            if scalar_holds(literal, &scalar, at_end) {
                break;
            }
            let after_index = self.cursor + scalar.length();
            let Some(next_byte) = self.source.as_bytes().get(after_index).copied() else {
                break;
            };
            if !closes_scalar(next_byte) {
                self.sealed = true;
                break;
            }
            self.holding_scalar = None;
            self.cursor += scalar.length();
            if !self.accept_value(scalar.to_json(), false) {
                self.cursor -= scalar.length();
                self.sealed = true;
                break;
            }
        }
    }

    fn feed_open_string(&mut self) -> StringOutcome {
        let Some(open) = self.open_string.as_mut() else {
            return StringOutcome::Bad;
        };
        let mut index = self.cursor;
        let source = &self.source;
        while index < source.len() {
            let Some(character) = source[index..].chars().next() else {
                return StringOutcome::Bad;
            };
            let char_len = character.len_utf8();

            if !open.pending.is_empty() {
                open.pending.push(character);
                index += char_len;
                let second = open.pending.chars().nth(1);
                if second == Some('u') {
                    if open.pending.len() < 6 {
                        continue;
                    }
                    let hex = &open.pending[2..6];
                    match parse_hex4(hex) {
                        Some(code) => {
                            if let Some(high) = open.high_surrogate.take() {
                                if (0xDC00..=0xDFFF).contains(&code) {
                                    let point = 0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00);
                                    if let Some(decoded) = char::from_u32(point) {
                                        if !open.broken {
                                            open.decoded.push(decoded);
                                        }
                                    } else {
                                        open.broken = true;
                                    }
                                } else {
                                    open.broken = true;
                                }
                            } else if (0xD800..=0xDBFF).contains(&code) {
                                open.high_surrogate = Some(code);
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                open.broken = true;
                            } else if let Some(decoded) = char::from_u32(code) {
                                if !open.broken {
                                    open.decoded.push(decoded);
                                }
                            } else {
                                open.broken = true;
                            }
                        }
                        None => {
                            open.broken = true;
                            open.high_surrogate = None;
                        }
                    }
                    open.pending.clear();
                    continue;
                }
                if open.high_surrogate.is_some() {
                    open.broken = true;
                    open.high_surrogate = None;
                }
                match second {
                    Some('"') => push_if_ok(open, '"'),
                    Some('\\') => push_if_ok(open, '\\'),
                    Some('/') => push_if_ok(open, '/'),
                    Some('b') => push_if_ok(open, '\u{0008}'),
                    Some('f') => push_if_ok(open, '\u{000c}'),
                    Some('n') => push_if_ok(open, '\n'),
                    Some('r') => push_if_ok(open, '\r'),
                    Some('t') => push_if_ok(open, '\t'),
                    _ => open.broken = true,
                }
                open.pending.clear();
                continue;
            }

            if character == '\\' {
                open.pending.push('\\');
                index += char_len;
                continue;
            }
            if open.high_surrogate.is_some() {
                open.broken = true;
                open.high_surrogate = None;
            }
            if character == '"' {
                self.cursor = index + char_len;
                return if open.broken {
                    StringOutcome::Bad
                } else {
                    StringOutcome::Closed
                };
            }
            if (character as u32) < 0x20 {
                open.broken = true;
                index += char_len;
                continue;
            }
            push_if_ok(open, character);
            index += char_len;
        }
        self.cursor = index;
        StringOutcome::Open
    }

    fn accept_structural(&mut self, token: u8) -> bool {
        let after_comma = self.last_was_comma;
        self.last_was_comma = false;
        if self.done {
            return false;
        }
        match token {
            b'{' | b'[' => {
                if self.frames.len() >= self.max_depth {
                    return false;
                }
                if let Some(frame) = self.frames.last() {
                    if !frame.items.is_array() && frame.phase == FramePhase::Key {
                        return false;
                    }
                    if matches!(frame.phase, FramePhase::Colon | FramePhase::Comma) {
                        return false;
                    }
                }
                self.open_container(token == b'[');
                true
            }
            b'}' | b']' => {
                let Some(frame) = self.frames.last() else {
                    return false;
                };
                let closes_array = token == b']';
                if closes_array != frame.items.is_array() {
                    return false;
                }
                if frame.phase == FramePhase::Colon {
                    return false;
                }
                if !closes_array && frame.phase == FramePhase::Value {
                    return false;
                }
                if after_comma {
                    self.trailing_comma = true;
                }
                self.close_frame();
                true
            }
            b':' => {
                let Some(frame) = self.frames.last_mut() else {
                    return false;
                };
                if frame.phase != FramePhase::Colon {
                    return false;
                }
                frame.phase = FramePhase::Value;
                true
            }
            b',' => {
                let Some(frame) = self.frames.last_mut() else {
                    return false;
                };
                if frame.phase != FramePhase::Comma {
                    return false;
                }
                frame.phase = if frame.items.is_array() {
                    FramePhase::Value
                } else {
                    FramePhase::Key
                };
                self.last_was_comma = true;
                true
            }
            _ => false,
        }
    }

    fn open_container(&mut self, is_array: bool) {
        let link = match self.frames.last() {
            None => PathSegment::Index(0),
            Some(parent) => match &parent.items {
                Container::Array(items) => PathSegment::Index(items.len()),
                Container::Object(_) => {
                    PathSegment::Key(parent.current_key.clone().unwrap_or_default())
                }
            },
        };
        let items = if is_array {
            Container::Array(Vec::new())
        } else {
            Container::Object(Vec::new())
        };
        let phase = if is_array {
            FramePhase::Value
        } else {
            FramePhase::Key
        };
        self.frames.push(OpenFrame {
            items,
            phase,
            current_key: None,
            link,
        });
    }

    fn close_frame(&mut self) {
        let Some(closed) = self.frames.pop() else {
            return;
        };
        let value = closed.items.into_json();
        self.attach_value(value, Some(&closed.link));
    }

    fn accept_value(&mut self, value: JsonValue, quoted: bool) -> bool {
        self.last_was_comma = false;
        if self.done {
            return false;
        }
        let Some(frame) = self.frames.last_mut() else {
            self.root_value = Some(value);
            self.done = true;
            return true;
        };
        if frame.phase == FramePhase::Key && quoted {
            if let JsonValue::String(key) = value {
                frame.current_key = Some(key);
                frame.phase = FramePhase::Colon;
                return true;
            }
            return false;
        }
        if frame.phase == FramePhase::Value {
            self.attach_value(value, None);
            return true;
        }
        false
    }

    fn attach_value(&mut self, value: JsonValue, _closed_link: Option<&PathSegment>) {
        let Some(parent) = self.frames.last_mut() else {
            self.root_value = Some(value);
            self.done = true;
            return;
        };
        match &mut parent.items {
            Container::Array(items) => items.push(value),
            Container::Object(fields) => {
                if let Some(key) = parent.current_key.take() {
                    upsert(fields, key, value);
                }
            }
        }
        parent.phase = FramePhase::Comma;
    }

    fn snapshot_value(&self) -> Option<JsonValue> {
        let tail = self.partial_tail();
        if self.frames.is_empty() {
            return tail.or_else(|| self.root_value.clone());
        }
        let mut child: Option<JsonValue> = None;
        for index in (0..self.frames.len()).rev() {
            let frame = &self.frames[index];
            let deepest = index == self.frames.len() - 1;
            let mut items = frame.items.clone();
            if let Some(nested) = child.take() {
                match &mut items {
                    Container::Array(arr) => arr.push(nested),
                    Container::Object(fields) => {
                        if let Some(key) = &frame.current_key {
                            upsert(fields, key.clone(), nested);
                        }
                    }
                }
            } else if deepest {
                if let Some(tail_val) = tail.clone() {
                    match &mut items {
                        Container::Array(arr) => arr.push(tail_val),
                        Container::Object(fields) => {
                            if let Some(key) = &frame.current_key {
                                upsert(fields, key.clone(), tail_val);
                            }
                        }
                    }
                }
            }
            child = Some(items.into_json());
        }
        child
    }

    fn build_step(&self) -> PartialStep {
        PartialStep {
            value: self.snapshot_value(),
            complete: self.is_complete(),
            open_path: self.open_path(),
            tail_open: self.tail_open(),
            error: self.error,
        }
    }
}

fn push_if_ok(open: &mut OpenString, character: char) {
    if !open.broken {
        open.decoded.push(character);
    }
}

fn upsert(fields: &mut Vec<(String, JsonValue)>, key: String, value: JsonValue) {
    if let Some(existing) = fields.iter_mut().find(|(field_key, _)| field_key == &key) {
        existing.1 = value;
        return;
    }
    fields.push((key, value));
}

fn parse_hex4(hex: &str) -> Option<u32> {
    if hex.len() != 4 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

fn literal_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut index = start;
    while index < bytes.len() {
        if matches!(
            bytes[index],
            b' ' | b'\n' | b'\r' | b'\t' | b'"' | b'{' | b'}' | b'[' | b']' | b':' | b','
        ) {
            break;
        }
        index += 1;
    }
    index
}

fn closes_scalar(byte: u8) -> bool {
    matches!(byte, b' ' | b'\n' | b'\r' | b'\t' | b',' | b'}' | b']')
}

fn is_scalar_prefix(literal: &str) -> bool {
    literal == "-"
        || "true".starts_with(literal)
        || "false".starts_with(literal)
        || "null".starts_with(literal)
}

fn is_complete_root_scalar(tail: &str) -> bool {
    if matches!(tail, "true" | "false" | "null") {
        return true;
    }
    if let Some(len) = scan_number_prefix(tail) {
        return len == tail.len();
    }
    false
}

fn read_scalar(literal: &str) -> Option<ScalarKind> {
    if literal.starts_with("true") {
        return Some(ScalarKind::Literal {
            length: 4,
            value: JsonValue::Boolean(true),
        });
    }
    if literal.starts_with("false") {
        return Some(ScalarKind::Literal {
            length: 5,
            value: JsonValue::Boolean(false),
        });
    }
    if literal.starts_with("null") {
        return Some(ScalarKind::Literal {
            length: 4,
            value: JsonValue::Null,
        });
    }
    let length = scan_number_prefix(literal)?;
    let number = literal[..length].parse::<f64>().ok()?;
    if !number.is_finite() {
        return None;
    }
    Some(ScalarKind::Number {
        length,
        value: number,
    })
}

fn scan_number_prefix(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    if bytes.get(index) == Some(&b'-') {
        index += 1;
    }
    let first_digit = *bytes.get(index)?;
    if !first_digit.is_ascii_digit() {
        return None;
    }
    if first_digit == b'0' {
        index += 1;
    } else {
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
    }
    if index < bytes.len() && bytes[index] == b'.' {
        let dot_pos = index;
        index += 1;
        let frac_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == frac_start {
            return Some(dot_pos);
        }
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        let exp_marker = index;
        index += 1;
        if index < bytes.len() && matches!(bytes[index], b'+' | b'-') {
            index += 1;
        }
        let exp_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        if index == exp_start {
            return Some(exp_marker);
        }
    }
    Some(index)
}

fn scalar_holds(literal: &str, scalar: &ScalarKind, at_end: bool) -> bool {
    if !at_end {
        return false;
    }
    let rest = &literal[scalar.length()..];
    if rest.is_empty() {
        return true;
    }
    scalar.is_numeric() && matches!(rest, "." | "e" | "E" | "e+" | "e-" | "E+" | "E-")
}

#[cfg(test)]
mod tests {
    use super::{PartialFeed, PathSegment};
    use crate::json_scan::{JsonValue, ScanError};

    #[test]
    fn streams_cutoff_string_and_reports_settled_frontier() {
        let mut feed = PartialFeed::new();
        let step1 = feed.push_text("{\"comments\":[\"c1\",\"c");
        assert!(!step1.complete);
        assert!(step1.tail_open);
        assert_eq!(
            step1.open_path,
            vec![
                PathSegment::Key("comments".to_string()),
                PathSegment::Index(1)
            ]
        );
        assert!(step1.is_settled(&[
            PathSegment::Key("comments".to_string()),
            PathSegment::Index(0)
        ]));
        assert!(!step1.is_settled(&[
            PathSegment::Key("comments".to_string()),
            PathSegment::Index(1)
        ]));
        assert!(!step1.is_settled(&[]));

        let step2 = feed.push_text("2\"]}");
        assert!(step2.complete);
        assert!(!step2.tail_open);
        assert!(step2.open_path.is_empty());
        assert!(step2.is_settled(&[]));
        assert!(step2.is_settled(&[
            PathSegment::Key("comments".to_string()),
            PathSegment::Index(1)
        ]));
    }

    #[test]
    fn rejects_invalid_utf8_and_truncated_utf8_on_finish() {
        let mut bad = PartialFeed::new();
        let step = bad.push(&[0xFF]);
        assert_eq!(step.error, Some(ScanError::InvalidUtf8));
        assert!(!step.is_settled(&[]));

        let mut trunc = PartialFeed::new();
        let pending = trunc.push(&[0xE2, 0x82]);
        assert_eq!(pending.error, None);
        let finished = trunc.finish();
        assert_eq!(finished.error, Some(ScanError::TruncatedUtf8));
    }

    #[test]
    fn handles_deep_nesting_without_stack_overflow() {
        let depth = 2000;
        let mut doc = String::with_capacity(depth * 2 + 1);
        for _ in 0..depth {
            doc.push('[');
        }
        doc.push('1');
        for _ in 0..depth {
            doc.push(']');
        }
        let mut feed = PartialFeed::with_max_depth(4096);
        let step = feed.push_text(&doc);
        assert!(step.complete);
        assert!(matches!(step.value, Some(JsonValue::Array(_))));
    }
}
