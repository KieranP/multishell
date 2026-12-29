//! What the app tells and asks over a window: its alerts and their words, its questions, and
//! what is up waiting on an answer.

pub(crate) mod alert_words;
pub(crate) mod alerts;
pub(crate) mod ask_failure;
pub(crate) mod presentations;
mod prompts;
pub(crate) mod questions;

pub(crate) use prompts::{Prompt, raise, title_over};
