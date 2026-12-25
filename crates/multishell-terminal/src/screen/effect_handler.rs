//! What the terminal calls back while it parses, one handler for all of it as
//! libghostty holds one. Each trait is beside what it answers for.

use std::cell::RefCell;
use std::rc::Rc;

use libghostty_vt::Terminal;
use libghostty_vt::error::Error;

use super::clipboard::ClipboardExchange;
use super::frame_hold::ShownFrame;

pub(super) struct EffectHandler {
    pub(super) clipboard: Rc<ClipboardExchange>,
    pub(super) shown: Rc<RefCell<ShownFrame>>,
}

impl EffectHandler {
    pub(super) fn register(self, terminal: &mut Terminal<'static>) -> Result<(), Error> {
        terminal
            .register_effects(self)?
            .with_on_pty_write()?
            .with_on_clipboard_read()?
            .with_on_clipboard_write()?
            .with_on_render_hold()?;
        Ok(())
    }
}
