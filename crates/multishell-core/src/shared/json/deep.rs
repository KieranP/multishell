//! Reads JSON nested deeper than serde_json's own 128 levels, as a tab split sixty deep is.

use serde::Deserialize;
use serde_json::Deserializer;

/// Past this, parsing, which recurses, could run out of a thread's stack.
const MOST_NESTING: usize = 512;

/// Fails past `MOST_NESTING`, as serde_json does past its own limit.
pub fn read_deep<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> serde_json::Result<T> {
    let mut deserializer = Deserializer::from_slice(bytes);
    if nesting(bytes) <= MOST_NESTING {
        deserializer.disable_recursion_limit();
    }
    let value = T::deserialize(&mut deserializer)?;
    deserializer.end()?;
    Ok(value)
}

/// How deep arrays and objects open, counted without recursing; brackets
/// inside strings do not count.
fn nesting(data: &[u8]) -> usize {
    let (mut depth, mut deepest) = (0_usize, 0_usize);
    let (mut is_in_string, mut is_escaped) = (false, false);
    for &byte in data {
        if is_in_string {
            match byte {
                _ if is_escaped => is_escaped = false,
                b'\\' => is_escaped = true,
                b'"' => is_in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => is_in_string = true,
            b'[' | b'{' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn json_is_read_to_the_deepest_nesting_and_refused_past_it() {
        let nested = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(read_deep::<Value>(nested(MOST_NESTING).as_bytes()).is_ok());
        assert!(read_deep::<Value>(nested(MOST_NESTING + 1).as_bytes()).is_err());
        let brackets_in_text = format!("\"{}\"", "[".repeat(MOST_NESTING + 1));
        assert!(read_deep::<Value>(brackets_in_text.as_bytes()).is_ok());
    }
}
