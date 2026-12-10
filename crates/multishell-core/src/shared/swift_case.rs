//! A fieldless enum the Swift build encoded without raw values, which it
//! wrote as `{"next":{}}`: the socket protocol keeps that spelling.

/// Implements serde for a fieldless enum as `{"<case>":{}}`, each variant
/// beside the word it is written as.
macro_rules! swift_case_enum {
    ($name:ident { $($variant:ident => $word:literal),+ $(,)? }) => {
        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                use ::serde::ser::SerializeMap;
                let word = match self { $(Self::$variant => $word),+ };
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry(word, &::serde_json::Map::new())?;
                map.end()
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let cases = <::std::collections::BTreeMap<String, ::serde_json::Map<String, ::serde_json::Value>>>::deserialize(deserializer)?;
                let mut words = cases.keys();
                match (words.next().map(String::as_str), words.next()) {
                    $((Some($word), None) => Ok(Self::$variant),)+
                    _ => Err(::serde::de::Error::custom(concat!("not one case of ", stringify!($name)))),
                }
            }
        }
    };
}
pub(crate) use swift_case_enum;

#[cfg(test)]
mod tests {
    #[derive(Debug, PartialEq)]
    enum Sample {
        Next,
        Previous,
    }

    swift_case_enum!(Sample { Next => "next", Previous => "previous" });

    #[test]
    fn a_case_is_written_as_its_word_over_an_empty_object() {
        assert_eq!(
            serde_json::to_string(&Sample::Next).unwrap(),
            r#"{"next":{}}"#
        );
        assert_eq!(
            serde_json::from_str::<Sample>(r#"{"previous":{}}"#).unwrap(),
            Sample::Previous
        );
    }

    #[test]
    fn anything_but_one_known_case_over_an_object_is_refused() {
        for line in [
            r#""next""#,
            r#"{}"#,
            r#"{"sideways":{}}"#,
            r#"{"next":{},"previous":{}}"#,
            r#"{"next":1}"#,
        ] {
            assert!(serde_json::from_str::<Sample>(line).is_err(), "{line}");
        }
    }
}
