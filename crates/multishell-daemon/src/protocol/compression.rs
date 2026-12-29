//! A frame's body made smaller for a network between the app and its daemon, and
//! made whole again. See docs/develop/daemon/overview.md.

use std::io::{self, Read, Write};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

/// Three quarters the bytes of level 1 for twice its time; level 6 saves little more.
const LEVEL: u32 = 3;

/// `body` compressed behind `kind`; `None` where that is no shorter.
pub(super) fn compressed(kind: u8, body: &[u8]) -> Option<Vec<u8>> {
    let mut encoder = ZlibEncoder::new(vec![kind], Compression::new(LEVEL));
    encoder.write_all(body).ok()?;
    let compressed = encoder.finish().ok()?;
    (compressed.len() < body.len()).then_some(compressed)
}

/// The kind and the body `compressed` was given. The peer is not trusted with how
/// far its bytes expand.
pub(super) fn expanded(compressed: &[u8], limit: usize) -> io::Result<(u8, Vec<u8>)> {
    let (kind, compressed) = compressed
        .split_first()
        .ok_or(io::ErrorKind::UnexpectedEof)?;
    let mut body = Vec::new();
    let length = ZlibDecoder::new(compressed)
        .take(limit as u64 + 1)
        .read_to_end(&mut body)?;
    if length > limit {
        return Err(io::Error::other("it expands past the limit"));
    }
    Ok((*kind, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanding_stops_at_the_limit() {
        let small = compressed(7, &[0; 100_000]).unwrap();
        assert!(expanded(&small, 99_999).is_err());
        assert_eq!(expanded(&small, 100_000).unwrap(), (7, vec![0; 100_000]));
    }

    #[test]
    fn a_compressed_body_cut_anywhere_is_refused() {
        let small = compressed(7, &b"one line of output\r\n".repeat(20)).unwrap();
        for length in 0..small.len() {
            assert!(expanded(&small[..length], 1000).is_err(), "cut at {length}");
        }
    }
}
