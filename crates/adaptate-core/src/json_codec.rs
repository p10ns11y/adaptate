//! Iterative (stack-safe) JSON encoding for [`JsonValue`].

use crate::json_scan::JsonValue;

enum EncodeTask<'a> {
    Value(&'a JsonValue),
    Raw(&'static str),
    Key(&'a str),
}

pub fn push_json_string(output: &mut String, text: &str) {
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{0008}' => output.push_str("\\b"),
            '\u{000c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            other if (other as u32) < 0x20 => {
                output.push_str(&format!("\\u{:04x}", other as u32));
            }
            other => output.push(other),
        }
    }
    output.push('"');
}

/// Encode `value` as strict JSON using an explicit stack so deep nesting cannot overflow the call stack.
pub fn encode_json_value(value: &JsonValue) -> String {
    let mut output = String::new();
    push_json_value(&mut output, value);
    output
}

pub fn push_json_value(output: &mut String, value: &JsonValue) {
    let mut stack = vec![EncodeTask::Value(value)];
    while let Some(task) = stack.pop() {
        match task {
            EncodeTask::Raw(text) => output.push_str(text),
            EncodeTask::Key(key) => {
                push_json_string(output, key);
                output.push(':');
            }
            EncodeTask::Value(current) => match current {
                JsonValue::Null => output.push_str("null"),
                JsonValue::Boolean(flag) => output.push_str(if *flag { "true" } else { "false" }),
                JsonValue::Number(number) => {
                    if number.is_finite() {
                        output.push_str(&format!("{number}"));
                    } else {
                        output.push_str("null");
                    }
                }
                JsonValue::String(text) => push_json_string(output, text),
                JsonValue::Array(items) => {
                    output.push('[');
                    stack.push(EncodeTask::Raw("]"));
                    for (index, item) in items.iter().enumerate().rev() {
                        stack.push(EncodeTask::Value(item));
                        if index > 0 {
                            stack.push(EncodeTask::Raw(","));
                        }
                    }
                }
                JsonValue::Object(fields) => {
                    output.push('{');
                    stack.push(EncodeTask::Raw("}"));
                    for (index, (key, field_value)) in fields.iter().enumerate().rev() {
                        stack.push(EncodeTask::Value(field_value));
                        stack.push(EncodeTask::Key(key));
                        if index > 0 {
                            stack.push(EncodeTask::Raw(","));
                        }
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::encode_json_value;
    use crate::json_scan::JsonValue;

    #[test]
    fn encodes_deeply_nested_arrays_iteratively() {
        let mut current = JsonValue::Number(1.0);
        for _ in 0..2000 {
            current = JsonValue::Array(vec![current]);
        }
        let encoded = encode_json_value(&current);
        assert_eq!(encoded.len(), 4001);
        assert!(encoded.starts_with("[[["));
        assert!(encoded.ends_with("]]]"));
    }

    #[test]
    fn encodes_objects_and_escapes() {
        let value = JsonValue::Object(vec![
            ("a".to_string(), JsonValue::String("x\n\"y\u{0001}".to_string())),
            ("b".to_string(), JsonValue::Array(vec![JsonValue::Boolean(true), JsonValue::Null])),
        ]);
        assert_eq!(
            encode_json_value(&value),
            "{\"a\":\"x\\n\\\"y\\u0001\",\"b\":[true,null]}"
        );
    }
}
