//! Swift wrote a UUID in capitals and read either case; serde's `uuid` writes
//! lower case, so ids on the socket and in answers go through here.

use serde::{Deserialize, Deserializer, Serializer};
use uuid::Uuid;

pub(crate) fn serialize<S: Serializer>(id: &Uuid, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&text(*id))
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Uuid, D::Error> {
    let text = String::deserialize(deserializer)?;
    parse(&text).ok_or_else(|| serde::de::Error::custom(format!("not a UUID: {text}")))
}

/// As Swift's `uuidString` spells it.
pub fn text(id: Uuid) -> String {
    id.hyphenated()
        .encode_upper(&mut Uuid::encode_buffer())
        .to_owned()
}

/// Only the hyphenated form, as Swift's `UUID(uuidString:)` reads only that.
pub fn parse(text: &str) -> Option<Uuid> {
    (text.len() == uuid::fmt::Hyphenated::LENGTH)
        .then(|| Uuid::try_parse(text).ok())
        .flatten()
}

/// For an `Option<Uuid>` field, left out where `None`.
pub(crate) mod optional {
    use serde::{Deserialize, Deserializer, Serializer};
    use uuid::Uuid;

    pub(crate) fn serialize<S: Serializer>(
        id: &Option<Uuid>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match id {
            Some(id) => serializer.serialize_some(&super::text(*id)),
            None => serializer.serialize_none(),
        }
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Uuid>, D::Error> {
        let Some(text) = Option::<String>::deserialize(deserializer)? else {
            return Ok(None);
        };
        super::parse(&text)
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom(format!("not a UUID: {text}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_written_in_capitals_and_read_in_either_case() {
        let id = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        assert_eq!(text(id), "01234567-89AB-CDEF-0123-456789ABCDEF");
        assert_eq!(parse("01234567-89ab-cdef-0123-456789abcdef"), Some(id));
        assert_eq!(parse(&text(id)), Some(id));
    }

    #[test]
    fn only_the_hyphenated_form_reads_as_an_id() {
        assert_eq!(parse("0123456789abcdef0123456789abcdef"), None);
        assert_eq!(parse("{01234567-89ab-cdef-0123-456789abcdef}"), None);
        assert_eq!(parse("not-an-id"), None);
        assert_eq!(parse(""), None);
    }
}
