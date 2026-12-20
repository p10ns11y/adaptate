use adaptate_core::{
    verify_in_memory, JsonValue, PartialFeed, PathSegment, PayloadObservation, ScanStatus,
    StreamScanner, Utf8Carry, Utf8DecodeError, VerifyFailure, VerifyManifest,
};

fn parse_json(text: &str) -> JsonValue {
    let mut scanner = StreamScanner::with_max_depth(64);
    let pushed = scanner.push_text(text);
    let snap = if pushed.status == ScanStatus::Ready {
        pushed
    } else {
        scanner.finish()
    };
    assert_eq!(snap.status, ScanStatus::Ready, "failed to parse JSON vector");
    assert_eq!(snap.values.len(), 1, "expected one JSON document");
    snap.values.into_iter().next().unwrap()
}

fn get_field<'a>(value: &'a JsonValue, key: &str) -> Option<&'a JsonValue> {
    let JsonValue::Object(fields) = value else {
        return None;
    };
    fields.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn as_array(value: &JsonValue) -> &[JsonValue] {
    match value {
        JsonValue::Array(items) => items.as_slice(),
        other => panic!("expected array, got {other:?}"),
    }
}

fn as_str(value: &JsonValue) -> &str {
    match value {
        JsonValue::String(s) => s.as_str(),
        other => panic!("expected string, got {other:?}"),
    }
}

fn as_bool(value: &JsonValue) -> bool {
    match value {
        JsonValue::Boolean(b) => *b,
        other => panic!("expected bool, got {other:?}"),
    }
}

fn as_u64(value: &JsonValue) -> u64 {
    match value {
        JsonValue::Number(n) => *n as u64,
        other => panic!("expected number, got {other:?}"),
    }
}

fn to_path(value: &JsonValue) -> Vec<PathSegment> {
    as_array(value)
        .iter()
        .map(|segment| match segment {
            JsonValue::String(k) => PathSegment::Key(k.clone()),
            JsonValue::Number(n) => PathSegment::Index(*n as usize),
            other => panic!("invalid path segment: {other:?}"),
        })
        .collect()
}

fn failure_reason(failure: &VerifyFailure) -> &'static str {
    match failure {
        VerifyFailure::MissingDigest => "missing-digest",
        VerifyFailure::InvalidDigest => "invalid-digest",
        VerifyFailure::InvalidManifest => "invalid-manifest",
        VerifyFailure::HashMismatch { .. } => "hash-mismatch",
        VerifyFailure::SizeMismatch { .. } => "size-mismatch",
        VerifyFailure::SizeBelowMin { .. } => "size-below-min",
        VerifyFailure::SizeAboveMax { .. } => "size-above-max",
        VerifyFailure::MimeMismatch { .. } => "mime-mismatch",
        VerifyFailure::FilenameMismatch { .. } => "filename-mismatch",
    }
}

#[test]
fn conformance_utf8_carry() {
    let raw = std::fs::read_to_string("../../spec/vectors/utf8-carry.json")
        .expect("read utf8-carry.json");
    let doc = parse_json(&raw);

    for sample in as_array(get_field(&doc, "valid").unwrap()) {
        let text = as_str(sample);
        let bytes = text.as_bytes();
        for split in 0..=bytes.len() {
            let mut carry = Utf8Carry::new();
            let first = carry.push_chunk(&bytes[..split]).expect("prefix");
            let second = carry.push_chunk(&bytes[split..]).expect("suffix");
            carry.finish().expect("finish");
            assert_eq!(format!("{first}{second}"), text, "split {split} on {text:?}");
        }
        let mut bytewise = Utf8Carry::new();
        let mut joined = String::new();
        for byte in bytes {
            joined.push_str(&bytewise.push_chunk(&[*byte]).expect("byte"));
        }
        bytewise.finish().expect("bytewise finish");
        assert_eq!(joined, text, "bytewise on {text:?}");
    }

    for sample in as_array(get_field(&doc, "invalid").unwrap()) {
        let bytes: Vec<u8> = as_array(sample).iter().map(|v| as_u64(v) as u8).collect();
        let mut carry = Utf8Carry::new();
        assert_eq!(
            carry.push_chunk(&bytes),
            Err(Utf8DecodeError::InvalidSequence),
            "expected invalid UTF-8 for {bytes:?}"
        );
    }

    for sample in as_array(get_field(&doc, "truncated").unwrap()) {
        let bytes: Vec<u8> = as_array(sample).iter().map(|v| as_u64(v) as u8).collect();
        let mut carry = Utf8Carry::new();
        assert!(carry.push_chunk(&bytes).is_ok());
        assert_eq!(
            carry.finish(),
            Err(Utf8DecodeError::TruncatedSequence),
            "expected truncated UTF-8 for {bytes:?}"
        );
    }
}

#[test]
fn conformance_stream_frontier() {
    let raw = std::fs::read_to_string("../../spec/vectors/stream-frontier.json")
        .expect("read stream-frontier.json");
    let doc = parse_json(&raw);

    for case in as_array(get_field(&doc, "cases").unwrap()) {
        let name = as_str(get_field(case, "name").unwrap());
        let chunks = as_array(get_field(case, "chunks").unwrap());
        let expected_steps = as_array(get_field(case, "steps").unwrap());
        let should_finish = get_field(case, "finish").is_some_and(as_bool);

        let mut feed = PartialFeed::new();
        let mut actual_steps = Vec::new();
        for chunk in chunks {
            actual_steps.push(feed.push_text(as_str(chunk)));
        }
        if should_finish {
            actual_steps.push(feed.finish());
        }
        assert_eq!(
            actual_steps.len(),
            expected_steps.len(),
            "step count mismatch in {name}"
        );

        for (index, (actual, expected)) in actual_steps.iter().zip(expected_steps.iter()).enumerate()
        {
            assert_eq!(
                actual.value.as_ref(),
                get_field(expected, "value"),
                "value mismatch in {name} step {index}"
            );
            assert_eq!(
                actual.complete,
                as_bool(get_field(expected, "complete").unwrap()),
                "complete mismatch in {name} step {index}"
            );
            assert_eq!(
                actual.open_path,
                to_path(get_field(expected, "openPath").unwrap()),
                "openPath mismatch in {name} step {index}"
            );
            assert_eq!(
                actual.tail_open,
                as_bool(get_field(expected, "tailOpen").unwrap()),
                "tailOpen mismatch in {name} step {index}"
            );
            for path in as_array(get_field(expected, "settled").unwrap()) {
                let path = to_path(path);
                assert!(
                    actual.is_settled(&path),
                    "expected settled {path:?} in {name} step {index}"
                );
            }
            for path in as_array(get_field(expected, "unsettled").unwrap()) {
                let path = to_path(path);
                assert!(
                    !actual.is_settled(&path),
                    "expected unsettled {path:?} in {name} step {index}"
                );
            }
        }
    }

    for case in as_array(get_field(&doc, "neverSettle").unwrap()) {
        let name = as_str(get_field(case, "name").unwrap());
        let chunks = as_array(get_field(case, "chunks").unwrap());
        let mut feed = PartialFeed::new();
        let mut last = None;
        for chunk in chunks {
            last = Some(feed.push_text(as_str(chunk)));
        }
        let step = last.expect("at least one chunk");
        assert!(!step.complete, "expected incomplete in {name}");
        assert_eq!(
            step.open_path,
            to_path(get_field(case, "openPath").unwrap()),
            "openPath mismatch in {name}"
        );
        assert_eq!(
            step.tail_open,
            as_bool(get_field(case, "tailOpen").unwrap()),
            "tailOpen mismatch in {name}"
        );
        for path in as_array(get_field(case, "unsettled").unwrap()) {
            let path = to_path(path);
            assert!(!step.is_settled(&path), "expected unsettled {path:?} in {name}");
        }
    }
}

#[test]
fn conformance_verify_manifest() {
    let raw = std::fs::read_to_string("../../spec/vectors/verify-manifest.json")
        .expect("read verify-manifest.json");
    let doc = parse_json(&raw);

    for case in as_array(get_field(&doc, "cases").unwrap()) {
        let name = as_str(get_field(case, "name").unwrap());
        let payload = as_str(get_field(case, "payload").unwrap()).as_bytes();
        let manifest_json = get_field(case, "manifest").unwrap();
        let observed_json = get_field(case, "observed").unwrap();

        let manifest = VerifyManifest {
            sha256: get_field(manifest_json, "sha256")
                .map(as_str)
                .unwrap_or_default()
                .to_string(),
            min_bytes: get_field(manifest_json, "minBytes").map(as_u64),
            max_bytes: get_field(manifest_json, "maxBytes").map(as_u64),
            exact_bytes: get_field(manifest_json, "exactBytes").map(as_u64),
            mime: get_field(manifest_json, "mime").map(|v| as_str(v).to_string()),
            filename: get_field(manifest_json, "filename").map(|v| as_str(v).to_string()),
        };
        let observed = PayloadObservation {
            mime: get_field(observed_json, "mime").map(|v| as_str(v).to_string()),
            filename: get_field(observed_json, "filename").map(|v| as_str(v).to_string()),
        };

        let expect_ok = as_bool(get_field(case, "ok").unwrap());
        let result = verify_in_memory(payload, &manifest, &observed);
        if expect_ok {
            let success = result.unwrap_or_else(|e| panic!("expected ok in {name}, got {e:?}"));
            assert_eq!(
                success.sha256,
                as_str(get_field(case, "expectedSha256").unwrap()),
                "sha256 mismatch in {name}"
            );
            assert_eq!(
                success.byte_length,
                as_u64(get_field(case, "expectedByteLength").unwrap()),
                "byteLength mismatch in {name}"
            );
        } else {
            let failure = result.expect_err(&format!("expected failure in {name}"));
            assert_eq!(
                failure_reason(&failure),
                as_str(get_field(case, "reason").unwrap()),
                "reason mismatch in {name}"
            );
        }
    }
}
