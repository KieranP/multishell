//! The PNGs programs send a terminal to show, by the Kitty graphics protocol.

use libghostty_vt::alloc::Allocator;
use libghostty_vt::sys::{DecodePng, DecodedImage, PNG_DECODER, RustPngDecoder};
use multishell_core::process_log::log_error;

/// Kitty's own limit, which libghostty applies only once a PNG is decoded.
const LONGEST_SIDE: u32 = 10_000;

/// For the whole process, and only before anything else of libghostty is used;
/// without it every terminal refuses PNGs.
pub fn accept_program_pngs() {
    if let Err(error) = PNG_DECODER.install(&BoundedPngDecoder) {
        log_error("setting terminals up to show PNG images", &error);
    }
}

struct BoundedPngDecoder;

impl DecodePng for BoundedPngDecoder {
    fn decode_png<'alloc>(
        &self,
        alloc: &'alloc Allocator<'_>,
        data: &[u8],
    ) -> Option<DecodedImage<'alloc>> {
        if !is_within_kittys_limit(data) {
            return None;
        }
        RustPngDecoder::new().decode_png(alloc, data)
    }
}

fn is_within_kittys_limit(png: &[u8]) -> bool {
    png_size(png).is_some_and(|(width, height)| width.max(height) <= LONGEST_SIDE)
}

/// From the header every PNG starts with.
fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    let header = data.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR")?;
    let (width, rest) = header.split_first_chunk()?;
    let (height, _) = rest.split_first_chunk()?;
    Some((u32::from_be_bytes(*width), u32::from_be_bytes(*height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_claiming(width: u32, height: u32) -> Vec<u8> {
        let start: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";
        let sides = [width.to_be_bytes(), height.to_be_bytes()].concat();
        [start, &sides, b"\x08\x06\0\0\0"].concat()
    }

    #[test]
    fn a_png_is_decoded_only_where_its_header_claims_no_side_over_kittys_limit() {
        assert!(is_within_kittys_limit(&png_claiming(10_000, 10_000)));
        assert!(!is_within_kittys_limit(&png_claiming(10_001, 1)));
        assert!(!is_within_kittys_limit(&png_claiming(1, u32::MAX)));
    }

    #[test]
    fn data_that_is_no_png_or_ends_in_its_header_is_not_decoded() {
        assert!(!is_within_kittys_limit(b"GIF89a"));
        assert!(!is_within_kittys_limit(&png_claiming(1, 1)[..20]));
    }
}
