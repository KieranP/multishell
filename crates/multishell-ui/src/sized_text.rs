//! Text at a size in lines as tall as macOS sets them, where GPUI's own are 1.618
//! times the size.

use gpui::{Styled, px};

use crate::metrics::text_line_height;

pub trait SizedText: Styled + Sized {
    fn sized_text(self, size: f32) -> Self {
        self.text_size(px(size))
            .line_height(px(text_line_height(size)))
    }
}

impl<E: Styled> SizedText for E {}
