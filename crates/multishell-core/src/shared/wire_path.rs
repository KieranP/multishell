//! A path on the wire: a string where its bytes are UTF-8, else
//! `{"bytes":[…]}`. Linux allows any bytes in a name; JSON strings do not.

use std::fmt;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use serde::de::{self, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

const BYTES_KEY: &str = "bytes";

pub fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
    match path.to_str() {
        Some(text) => serializer.serialize_str(text),
        None => {
            let mut map = serializer.serialize_map(Some(1))?;
            map.serialize_entry(BYTES_KEY, path.as_os_str().as_bytes())?;
            map.end()
        }
    }
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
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

#[derive(Deserialize)]
struct Received(#[serde(deserialize_with = "deserialize")] PathBuf);

/// For an `Option<PathBuf>`.
pub mod option {
    use super::*;

    pub fn serialize<S: Serializer>(
        path: &Option<PathBuf>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match path {
            Some(path) => super::serialize(path, serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<PathBuf>, D::Error> {
        let received = Option::<Received>::deserialize(deserializer)?;
        Ok(received.map(|it| it.0))
    }
}

/// For a `Vec<PathBuf>`.
pub mod list {
    use super::*;

    #[derive(Serialize)]
    struct Sent<'a>(#[serde(serialize_with = "super::serialize")] &'a Path);

    pub fn serialize<S: Serializer>(paths: &[PathBuf], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(paths.iter().map(|path| Sent(path)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<PathBuf>, D::Error> {
        let received = Vec::<Received>::deserialize(deserializer)?;
        Ok(received.into_iter().map(|it| it.0).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Carrier {
        #[serde(with = "super")]
        path: PathBuf,
        #[serde(default, with = "super::option")]
        maybe: Option<PathBuf>,
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct ListCarrier {
        #[serde(with = "super::list")]
        paths: Vec<PathBuf>,
    }

    #[test]
    fn a_list_of_paths_keeps_an_odd_one_as_its_bytes() {
        let carrier = ListCarrier {
            paths: vec![
                PathBuf::from("/srv/api"),
                PathBuf::from(OsStr::from_bytes(b"/a\xff")),
            ],
        };
        let text = serde_json::to_string(&carrier).unwrap();
        assert_eq!(text, r#"{"paths":["/srv/api",{"bytes":[47,97,255]}]}"#);
        assert_eq!(serde_json::from_str::<ListCarrier>(&text).unwrap(), carrier);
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
