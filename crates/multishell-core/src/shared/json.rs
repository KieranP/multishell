//! JSON written as state files and committed `.multishell.json` files already
//! hold it, so one saves back byte for byte and diffs cleanly.

mod deep;
mod hand_edited;

use std::cmp::Ordering;

use serde::Serialize;
use serde_json::{Map, Number, Value};

pub use deep::read_deep;
pub use hand_edited::read_hand_edited;

type KeyOrder = fn(&str, &str) -> Ordering;

/// Past 2^53 a double is no longer every integer, and is spelled with an
/// exponent from there.
const LARGEST_EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;
/// Below this magnitude an exponent is written, as C's `%g` does.
const SMALLEST_PLAIN_EXPONENT: i32 = -4;

/// For a file someone may read or diff, and an answer a person reads: indented by two, keys
/// sorted, `" : "` between key and value, an empty container opened over a blank line.
pub fn pretty_text<T: Serialize>(value: &T) -> serde_json::Result<String> {
    let mut out = String::new();
    write_value(&serde_json::to_value(value)?, Some(0), str::cmp, &mut out);
    Ok(out)
}

/// `pretty_text` with keys sorted by `order`, for another program's file.
pub fn pretty_text_with_keys_in(order: KeyOrder, object: &Map<String, Value>) -> String {
    let mut out = String::new();
    write_object(object, Some(0), order, &mut out);
    out
}

/// `pretty_text` as the bytes a file holds.
pub(crate) fn file_bytes<T: Serialize>(value: &T) -> serde_json::Result<Vec<u8>> {
    pretty_text(value).map(String::into_bytes)
}

/// One newline-terminated line of compact JSON with sorted keys, for the
/// socket: a report, a request and a reply alike.
pub fn socket_line<T: Serialize>(value: &T) -> serde_json::Result<String> {
    let mut out = String::new();
    write_value(&serde_json::to_value(value)?, None, str::cmp, &mut out);
    out.push('\n');
    Ok(out)
}

/// `indent` is the pretty depth, `None` for compact. Keys are sorted here
/// rather than trusting `Map`, which keeps insertion order under a feature.
fn write_value(value: &Value, indent: Option<usize>, order: KeyOrder, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&number_text(number)),
        Value::String(text) => write_string(text, out),
        Value::Array(items) => {
            let items: Vec<(Option<&str>, &Value)> = items.iter().map(|it| (None, it)).collect();
            write_container(('[', ']'), &items, indent, order, out);
        }
        Value::Object(map) => write_object(map, indent, order, out),
    }
}

fn write_object(
    map: &Map<String, Value>,
    indent: Option<usize>,
    order: KeyOrder,
    out: &mut String,
) {
    let mut entries: Vec<(Option<&str>, &Value)> = map
        .iter()
        .map(|(key, it)| (Some(key.as_str()), it))
        .collect();
    entries.sort_by(|a, b| order(a.0.unwrap_or(""), b.0.unwrap_or("")));
    write_container(('{', '}'), &entries, indent, order, out);
}

fn write_container(
    (open, close): (char, char),
    entries: &[(Option<&str>, &Value)],
    indent: Option<usize>,
    order: KeyOrder,
    out: &mut String,
) {
    out.push(open);
    let Some(depth) = indent else {
        for (index, (key, value)) in entries.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            if let Some(key) = key {
                write_string(key, out);
                out.push(':');
            }
            write_value(value, None, order, out);
        }
        out.push(close);
        return;
    };
    if entries.is_empty() {
        out.push_str("\n\n");
    }
    for (index, (key, value)) in entries.iter().enumerate() {
        out.push_str(if index > 0 { ",\n" } else { "\n" });
        push_indent(depth + 1, out);
        if let Some(key) = key {
            write_string(key, out);
            out.push_str(" : ");
        }
        write_value(value, Some(depth + 1), order, out);
    }
    if !entries.is_empty() {
        out.push('\n');
    }
    push_indent(depth, out);
    out.push(close);
}

fn push_indent(depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// `serde_json` escapes quotes, backslashes and control characters only, `/`
/// left bare, as the files already saved have them.
fn write_string(text: &str, out: &mut String) {
    out.push_str(&Value::String(text.to_owned()).to_string());
}

fn number_text(number: &Number) -> String {
    match number.as_f64() {
        Some(double) if !number.is_i64() && !number.is_u64() => double_text(double),
        _ => number.to_string(),
    }
}

/// A whole number without `.0`, an exponent signed and at
/// least two digits, as in `1e+16` and `1.5e-07`.
fn double_text(double: f64) -> String {
    if double.fract() == 0.0 && double.abs() <= LARGEST_EXACT_INTEGER {
        let whole = format!("{double:.0}");
        return if whole == "0" && double.is_sign_negative() {
            "-0".to_owned()
        } else {
            whole
        };
    }
    let scientific = format!("{double:e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return double.to_string();
    };
    let Ok(exponent) = exponent.parse::<i32>() else {
        return double.to_string();
    };
    if exponent < SMALLEST_PLAIN_EXPONENT || double.abs() > LARGEST_EXACT_INTEGER {
        let sign = if exponent < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exponent.abs())
    } else {
        double.to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;

    #[test]
    fn a_file_is_indented_by_two_with_a_space_each_side_of_a_colon() {
        let value = json!({"b": [1, 2], "a": {"x": "/y"}});
        let written = String::from_utf8(file_bytes(&value).unwrap()).unwrap();
        assert_eq!(
            written,
            "{\n  \"a\" : {\n    \"x\" : \"/y\"\n  },\n  \"b\" : [\n    1,\n    2\n  ]\n}"
        );
    }

    #[test]
    fn an_empty_container_opens_over_a_blank_line() {
        let value = json!({"a": {"x": {}}, "b": [[], [1]]});
        let written = String::from_utf8(file_bytes(&value).unwrap()).unwrap();
        assert_eq!(
            written,
            "{\n  \"a\" : {\n    \"x\" : {\n\n    }\n  },\n  \"b\" : [\n    [\n\n    ],\n    [\n      1\n    ]\n  ]\n}"
        );
        assert_eq!(
            String::from_utf8(file_bytes(&BTreeMap::<String, i32>::new()).unwrap()).unwrap(),
            "{\n\n}"
        );
    }

    #[test]
    fn keys_sort_by_their_bytes() {
        let value = json!({"z": 1, "Z": 1, "a_b": 1, "a-b": 1, "aB": 1, "ab": 1, "é": 1});
        assert_eq!(
            socket_line(&value).unwrap(),
            "{\"Z\":1,\"a-b\":1,\"aB\":1,\"a_b\":1,\"ab\":1,\"z\":1,\"é\":1}\n"
        );
    }

    #[test]
    fn keys_go_in_the_order_a_caller_gives_at_every_depth() {
        let Value::Object(object) = json!({"a": {"x": 1, "y": 2}, "b": 1}) else {
            panic!("not an object")
        };
        assert_eq!(
            pretty_text_with_keys_in(|a, b| b.cmp(a), &object),
            "{\n  \"b\" : 1,\n  \"a\" : {\n    \"y\" : 2,\n    \"x\" : 1\n  }\n}"
        );
    }

    #[test]
    fn a_whole_double_has_no_fraction_and_an_exponent_has_a_sign_and_two_digits() {
        let doubles = [
            1e15,
            1e16,
            2e16,
            9_007_199_254_740_992.0,
            0.0001,
            0.00001,
            123_456_789.123,
            -0.0,
            1.0 / 3.0,
            5e-324,
            f64::MAX,
            0.5,
            1e21,
            12_345_678_912_345.5,
            802_396_813.456,
        ];
        assert_eq!(
            socket_line(&doubles).unwrap(),
            "[1000000000000000,1e+16,2e+16,9007199254740992,0.0001,1e-05,123456789.123,-0,\
             0.3333333333333333,5e-324,1.7976931348623157e+308,0.5,1e+21,12345678912345.5,\
             802396813.456]\n"
        );
    }

    #[test]
    fn strings_escape_control_characters_and_leave_slashes_bare() {
        assert_eq!(
            socket_line(&"a\u{1}\u{7f}\u{2028}é/\"\\\t").unwrap(),
            "\"a\\u0001\u{7f}\u{2028}é/\\\"\\\\\\t\"\n"
        );
    }

    #[test]
    fn integers_keep_their_plain_spelling() {
        assert_eq!(socket_line(&[0_i64, -3, 42]).unwrap(), "[0,-3,42]\n");
    }
}
