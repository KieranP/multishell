//! Names in the order Finder lists them: case aside, and `Theme 2` before
//! `Theme 10`, as Swift's `localizedStandardCompare` ordered them.

use std::cmp::Ordering;

pub fn finder_order(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let order = number_order(&digits(&mut a), &digits(&mut b));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn digits(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut run = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        run.push(digit);
    }
    run
}

/// By value, however many zeros lead, without parsing a run too long for any
/// integer type.
fn number_order(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_is_ignored_and_runs_of_digits_compare_by_value() {
        assert_eq!(finder_order("feat-2", "feat-10"), Ordering::Less);
        assert_eq!(finder_order("Fix", "fix"), Ordering::Equal);
        assert_eq!(finder_order("alpha", "Beta"), Ordering::Less);
        assert_eq!(finder_order("v007", "v7"), Ordering::Equal);
        assert_eq!(finder_order("a", "ab"), Ordering::Less);
    }
}
