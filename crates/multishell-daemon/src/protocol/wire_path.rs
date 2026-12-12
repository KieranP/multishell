//! A path on the wire: a string where its bytes are UTF-8, else
//! `{"bytes":[…]}`. Linux allows any bytes in a name; JSON strings do not.

use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserializer, Serializer};

const BYTES_KEY: &str = "bytes";

pub(crate) fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
    match path.to_str() {
        Some(text) => serializer.serialize_str(text),
        None => {
            let mut map = serializer.serialize_map(Some(1))?;
            map.serialize_entry(BYTES_KEY, path.as_os_str().as_bytes())?;
            map.end()
        }
    }
}

pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
    deserializer.deserialize_any(PathVisitor)
}

struct PathVisitor;

impl<'de> Visitor<'de> for PathVisitor {
    type Value = PathBuf;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a path as a string or as {\"bytes\": [...]}")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<PathBuf, E> {
        Ok(PathBuf::from(text))
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<PathBuf, M::Error> {
        let mut bytes: Option<Vec<u8>> = None;
        while let Some(key) = map.next_key::<String>()? {
            if key == BYTES_KEY {
                bytes = Some(map.next_value()?);
            } else {
                map.next_value::<de::IgnoredAny>()?;
            }
        }
        let bytes = bytes.ok_or_else(|| de::Error::missing_field(BYTES_KEY))?;
        Ok(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
    }
}

/// For an `Option<PathBuf>`.
pub(crate) mod option {
    use super::*;

    pub(crate) fn serialize<S: Serializer>(
        path: &Option<PathBuf>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match path {
            Some(path) => super::serialize(path, serializer),
            None => serializer.serialize_none(),
        }
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PathBuf>, D::Error> {
        deserializer.deserialize_option(OptionVisitor)
    }

    struct OptionVisitor;

    impl<'de> Visitor<'de> for OptionVisitor {
        type Value = Option<PathBuf>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("null or a path")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            super::deserialize(deserializer).map(Some)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use std::ffi::OsStr;

    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Carrier {
        #[serde(with = "super")]
        path: PathBuf,
        #[serde(default, with = "super::option")]
        maybe: Option<PathBuf>,
    }

    #[test]
    fn a_utf8_path_is_a_plain_string_and_an_odd_one_is_its_bytes() {
        let plain = Carrier {
            path: PathBuf::from("/srv/api"),
            maybe: None,
        };
        assert_eq!(
            serde_json::to_string(&plain).unwrap(),
            r#"{"path":"/srv/api","maybe":null}"#
        );
        let odd = Carrier {
            path: PathBuf::from(OsStr::from_bytes(b"/a\xff")),
            maybe: Some(PathBuf::from(OsStr::from_bytes(b"\xfe"))),
        };
        let text = serde_json::to_string(&odd).unwrap();
        assert_eq!(
            text,
            r#"{"path":{"bytes":[47,97,255]},"maybe":{"bytes":[254]}}"#
        );
        assert_eq!(serde_json::from_str::<Carrier>(&text).unwrap(), odd);
    }

    #[test]
    fn a_missing_optional_path_reads_as_none() {
        let read: Carrier = serde_json::from_str(r#"{"path":"/x"}"#).unwrap();
        assert_eq!(read.maybe, None);
    }
}
