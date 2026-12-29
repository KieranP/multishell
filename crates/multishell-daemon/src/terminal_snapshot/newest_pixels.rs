//! An encoder's records with the pixels of its newest images, up to a limit, and no others.

use std::collections::VecDeque;
use std::io::{self, Write};

use super::{ENVELOPE_LENGTH, RECORD_HEADER_LENGTH, RecordHeader};

const IMAGE_PIXELS_TAG: u16 = 9;

pub(super) struct NewestPixels {
    limit: usize,
    records: Vec<u8>,
    /// Oldest first, as the encoder writes them.
    pixels: VecDeque<Vec<u8>>,
    pixels_length: usize,
    /// Where in `records` they go: anywhere past the one that says the terminal is ready.
    pixels_place: Option<usize>,
    header: Vec<u8>,
    left_in_payload: usize,
    payload: Payload,
}

#[derive(Clone, Copy)]
enum Payload {
    Record,
    Pixels,
    TooLongPixels,
}

impl NewestPixels {
    pub(super) fn up_to(limit: usize) -> NewestPixels {
        NewestPixels {
            limit,
            records: Vec::new(),
            pixels: VecDeque::new(),
            pixels_length: 0,
            pixels_place: None,
            header: Vec::with_capacity(RECORD_HEADER_LENGTH),
            left_in_payload: ENVELOPE_LENGTH,
            payload: Payload::Record,
        }
    }

    pub(super) fn snapshot(self) -> Vec<u8> {
        let Some(place) = self.pixels_place.filter(|_| !self.pixels.is_empty()) else {
            return self.records;
        };
        let (before, after) = self.records.split_at(place);
        let mut whole = Vec::with_capacity(self.records.len() + self.pixels_length);
        whole.extend_from_slice(before);
        self.pixels
            .iter()
            .for_each(|record| whole.extend_from_slice(record));
        whole.extend_from_slice(after);
        whole
    }

    fn take_header(&mut self, piece: &[u8]) {
        self.header.extend_from_slice(piece);
        let Some(whole) = self.header.first_chunk() else {
            return;
        };
        let header = RecordHeader::read(*whole);
        self.left_in_payload = header.payload_length;
        if header.tag != IMAGE_PIXELS_TAG {
            self.payload = Payload::Record;
            self.records.extend_from_slice(&self.header);
        } else if RECORD_HEADER_LENGTH + header.payload_length > self.limit {
            self.payload = Payload::TooLongPixels;
        } else {
            self.payload = Payload::Pixels;
            self.make_room_for(RECORD_HEADER_LENGTH + header.payload_length);
            self.pixels_place.get_or_insert(self.records.len());
            self.pixels.push_back(self.header.clone());
        }
        self.header.clear();
    }

    fn make_room_for(&mut self, record_length: usize) {
        self.pixels_length += record_length;
        while self.pixels_length > self.limit {
            let Some(oldest) = self.pixels.pop_front() else {
                return;
            };
            self.pixels_length -= oldest.len();
        }
    }

    fn take_payload(&mut self, piece: &[u8]) {
        self.left_in_payload -= piece.len();
        match self.payload {
            Payload::Record => self.records.extend_from_slice(piece),
            Payload::Pixels => self
                .pixels
                .iter_mut()
                .next_back()
                .into_iter()
                .for_each(|record| record.extend_from_slice(piece)),
            Payload::TooLongPixels => {}
        }
    }
}

impl Write for NewestPixels {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut left = bytes;
        while !left.is_empty() {
            let is_header = self.left_in_payload == 0;
            let wanted = if is_header {
                RECORD_HEADER_LENGTH - self.header.len()
            } else {
                self.left_in_payload
            };
            let (piece, later) = left.split_at(wanted.min(left.len()));
            if is_header {
                self.take_header(piece);
            } else {
                self.take_payload(piece);
            }
            left = later;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use libghostty_vt::Terminal;

    use super::super::{PIXELS_ACROSS_SSH, restored, taken_of, vt_text, with_fewer_pixels};
    use super::*;

    const SIDE: usize = 64;
    const IMAGE_BYTES: usize = SIDE * SIDE * 4;

    fn showing(images: &[u8]) -> Terminal<'static> {
        let mut terminal = Terminal::new(20, 40).unwrap();
        terminal.resize(20, 40, 8, 16).unwrap();
        for id in images {
            let pixels = BASE64_STANDARD.encode([*id; IMAGE_BYTES]);
            let image = format!("\x1b_Ga=T,f=32,s={SIDE},v={SIDE},i={id},q=2;{pixels}\x1b\\");
            terminal.vt_write(image.as_bytes());
        }
        terminal.vt_write(b"after");
        terminal
    }

    fn pixels_of(terminal: &Terminal<'_>, id: u8) -> Option<Vec<u8>> {
        let graphics = terminal.kitty_graphics().unwrap();
        graphics
            .image(id.into())?
            .data()
            .unwrap()
            .map(<[u8]>::to_vec)
    }

    fn kept_up_to(limit: usize, terminal: &mut Terminal<'_>) -> Terminal<'static> {
        let mut kept = NewestPixels::up_to(limit);
        terminal.encode_snapshot(&mut kept).unwrap();
        restored(&kept.snapshot()).unwrap()
    }

    #[test]
    fn a_snapshot_brings_back_every_image_with_its_pixels() {
        let again = restored(&taken_of(&mut showing(&[1, 2, 3])).unwrap()).unwrap();
        for id in [1, 2, 3] {
            assert_eq!(pixels_of(&again, id), Some(vec![id; IMAGE_BYTES]));
        }
    }

    #[test]
    fn past_the_limit_the_newest_images_keep_their_pixels() {
        let again = kept_up_to(IMAGE_BYTES * 5 / 2, &mut showing(&[1, 2, 3]));
        assert_eq!(pixels_of(&again, 1), None);
        assert_eq!(pixels_of(&again, 2), Some(vec![2; IMAGE_BYTES]));
        assert_eq!(pixels_of(&again, 3), Some(vec![3; IMAGE_BYTES]));
    }

    #[test]
    fn an_image_past_the_limit_alone_costs_no_other_its_pixels() {
        let mut terminal = showing(&[1]);
        let pixels = BASE64_STANDARD.encode(vec![9; IMAGE_BYTES * 4]);
        let double = SIDE * 2;
        terminal.vt_write(
            format!("\x1b_Ga=T,f=32,s={double},v={double},i=9,q=2;{pixels}\x1b\\").as_bytes(),
        );
        let again = kept_up_to(IMAGE_BYTES * 2, &mut terminal);
        assert_eq!(pixels_of(&again, 1), Some(vec![1; IMAGE_BYTES]));
        assert_eq!(pixels_of(&again, 9), None);
    }

    #[tokio::test]
    async fn a_snapshot_sent_over_ssh_has_fewer_pixels_and_every_line() {
        let side = 1400;
        let mut terminal = Terminal::new(20, 400).unwrap();
        terminal.resize(20, 400, 8, 16).unwrap();
        terminal
            .set_kitty_image_storage_limit(Some(1 << 24))
            .unwrap();
        for id in [1, 2] {
            let pixels = BASE64_STANDARD.encode(vec![id; side * side * 3]);
            let image = format!("\x1b_Ga=T,f=24,s={side},v={side},i={id},q=2;{pixels}\x1b\\");
            terminal.vt_write(image.as_bytes());
        }
        terminal.vt_write(b"after");
        let here = taken_of(&mut terminal).unwrap();

        let there = with_fewer_pixels(here.clone()).await;

        assert!(here.len() > PIXELS_ACROSS_SSH);
        assert!(there.len() < PIXELS_ACROSS_SSH);
        let again = restored(&there).unwrap();
        assert_eq!(pixels_of(&again, 1), None);
        assert!(pixels_of(&again, 2).is_some());
        assert!(vt_text(&again).unwrap().contains("after"));
    }
}
