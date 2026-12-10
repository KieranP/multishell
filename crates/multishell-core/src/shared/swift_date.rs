//! A moment written as Foundation's `JSONEncoder` wrote a `Date`: seconds
//! since 2001-01-01 UTC as a double.
//! `#[serde(with = "swift_date")]`, or `swift_date::optional` for an `Option`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serializer};

/// Seconds from the Unix epoch to Foundation's reference date.
const REFERENCE_DATE_SINCE_UNIX_EPOCH: u64 = 978_307_200;

fn reference_date() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(REFERENCE_DATE_SINCE_UNIX_EPOCH)
}

pub fn seconds_since_reference_date(moment: SystemTime) -> f64 {
    match moment.duration_since(reference_date()) {
        Ok(after) => after.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    }
}

/// `None` for a value no `SystemTime` holds, such as NaN or infinity.
pub fn moment(seconds_since_reference_date: f64) -> Option<SystemTime> {
    let offset = Duration::try_from_secs_f64(seconds_since_reference_date.abs()).ok()?;
    if seconds_since_reference_date < 0.0 {
        reference_date().checked_sub(offset)
    } else {
        reference_date().checked_add(offset)
    }
}

pub fn serialize<S: Serializer>(moment: &SystemTime, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64(seconds_since_reference_date(*moment))
}

pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<SystemTime, D::Error> {
    let seconds = f64::deserialize(deserializer)?;
    moment(seconds).ok_or_else(|| serde::de::Error::custom(format!("{seconds} is no moment")))
}

pub mod optional {
    use super::*;

    pub fn serialize<S: Serializer>(
        moment: &Option<SystemTime>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match moment {
            Some(moment) => super::serialize(moment, serializer),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<SystemTime>, D::Error> {
        Option::<f64>::deserialize(deserializer)?
            .map(|seconds| {
                moment(seconds)
                    .ok_or_else(|| serde::de::Error::custom(format!("{seconds} is no moment")))
            })
            .transpose()
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use super::*;

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Stamped {
        #[serde(with = "super")]
        at: SystemTime,
    }

    #[test]
    fn a_moment_is_written_as_seconds_since_two_thousand_and_one() {
        let at = UNIX_EPOCH + Duration::from_millis(978_307_200_000 + 12_345_678);
        let written = serde_json::to_string(&Stamped { at }).unwrap();
        assert_eq!(written, r#"{"at":12345.678}"#);
        assert_eq!(serde_json::from_str::<Stamped>(&written).unwrap().at, at);
    }

    #[test]
    fn a_moment_before_the_reference_date_is_negative() {
        let at = UNIX_EPOCH + Duration::from_secs(978_307_190);
        assert_eq!(seconds_since_reference_date(at), -10.0);
        assert_eq!(moment(-10.0), Some(at));
    }
}
