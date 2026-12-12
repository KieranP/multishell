//! Generated ids, written as Foundation wrote a `UUID`: upper-case hex with
//! hyphens. A lower-case one from elsewhere still reads.

/// A UUID-backed id type with Foundation's spelling.
macro_rules! uuid_id {
    ($(#[$attribute:meta])* $name:ident) => {
        $(#[$attribute])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(::uuid::Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(::uuid::Uuid::new_v4())
            }

            pub fn from_uuid(uuid: ::uuid::Uuid) -> Self {
                Self(uuid)
            }

            pub fn uuid(self) -> ::uuid::Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                let mut buffer = ::uuid::Uuid::encode_buffer();
                formatter.write_str(self.0.hyphenated().encode_upper(&mut buffer))
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = ::uuid::Error;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                ::uuid::Uuid::parse_str(text).map(Self)
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <::std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
                text.parse().map_err(::serde::de::Error::custom)
            }
        }
    };
}
pub(crate) use uuid_id;

uuid_id!(
    /// A terminal session, the pane a shell runs in; reports name it.
    SessionId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_written_upper_case_as_foundation_wrote_it() {
        let id: SessionId = "e621e1f8-c36c-495a-93fc-0c247a3e6e5f".parse().unwrap();
        assert_eq!(
            serde_json::to_string(&id).unwrap(),
            "\"E621E1F8-C36C-495A-93FC-0C247A3E6E5F\""
        );
    }

    #[test]
    fn an_id_reads_back_whichever_case_it_was_written_in() {
        let upper: SessionId =
            serde_json::from_str("\"E621E1F8-C36C-495A-93FC-0C247A3E6E5F\"").unwrap();
        let lower: SessionId =
            serde_json::from_str("\"e621e1f8-c36c-495a-93fc-0c247a3e6e5f\"").unwrap();
        assert_eq!(upper, lower);
        assert!(serde_json::from_str::<SessionId>("\"nope\"").is_err());
    }
}
