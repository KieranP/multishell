//! When a Markdown or SVG tab has a Rendered side, and the page it keeps while it shows it.

use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, IntoElement, Subscription, Window,
};
use multishell_core::model::settings::FileTabRendering;

use super::diff_rows::{DiffRow, FileRows, RowKind};
use super::file_tab::{FileTab, Shown};
use super::file_tab_view::{chosen_rendering, notice};
use super::rendered_page::{PageBuilt, PageSource, RenderedFileKind, RenderedPage, page_style};
use crate::appearance::Appearance;
use crate::words::t;

pub(super) struct TabPage {
    pub(super) view: Entity<RenderedPage>,
    /// What its text was last taken from.
    rows: Arc<FileRows>,
    _paces_reads: Subscription,
}

fn is_on_disk(row: &DiffRow) -> bool {
    row.kind != RowKind::Removed
}

fn text_on_disk(rows: &FileRows) -> Arc<str> {
    let lines: Vec<&str> = rows
        .unified
        .iter()
        .filter(|row| is_on_disk(row))
        .map(DiffRow::line)
        .collect();
    lines.join("\n").into()
}

impl FileTab {
    /// `None` where the bar offers no Rendered side: a notice, rows let go of or a deleted
    /// file's removed lines have nothing to render.
    fn renderable(&self) -> Option<(RenderedFileKind, &Arc<FileRows>)> {
        let Shown::Text(rows) = &self.shown else {
            return None;
        };
        let kind = RenderedFileKind::of(&self.path)?;
        rows.unified.iter().any(is_on_disk).then_some((kind, rows))
    }

    pub(super) fn offers_rendering(&self) -> bool {
        self.renderable().is_some()
    }

    /// The tab draws its file as a page, with none of its changes.
    pub(crate) fn shows_page(&self, cx: &App) -> bool {
        chosen_rendering(cx) == FileTabRendering::Rendered && self.offers_rendering()
    }

    /// The page in place of the rows, `None` on the Source side, where a page is let go of.
    pub(super) fn page_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<FileTab>,
    ) -> Option<AnyElement> {
        let renderable = self
            .renderable()
            .filter(|_| chosen_rendering(cx) == FileTabRendering::Rendered)
            .map(|(kind, rows)| (kind, rows.clone()));
        let Some((kind, rows)) = renderable else {
            self.page = None;
            return None;
        };
        let kept_text = self
            .page
            .as_ref()
            .filter(|page| Arc::ptr_eq(&page.rows, &rows))
            .map(|page| page.view.read(cx).text());
        let source = PageSource {
            kind,
            text: kept_text.unwrap_or_else(|| text_on_disk(&rows)),
            style: page_style(cx),
        };
        let page = match self.page.take() {
            Some(page) => {
                page.view.update(cx, |view, cx| view.set_source(source, cx));
                TabPage { rows, ..page }
            }
            None => {
                self.drop_selection();
                self.open_page(source, rows, cx)
            }
        };
        self.forget_what_rows_were_asked_to_show();
        self.take_keyboard_from_undrawn_find(window, cx);
        let is_undrawable = page.view.read(cx).is_undrawable();
        let view = page.view.clone();
        self.page = Some(page);
        if is_undrawable {
            let appearance = cx.global::<Appearance>();
            let text = t!("file-page-undrawable-notice");
            return Some(notice(&text, None, appearance.theme, appearance.metrics));
        }
        Some(view.into_any_element())
    }

    fn open_page(
        &self,
        source: PageSource,
        rows: Arc<FileRows>,
        cx: &mut Context<FileTab>,
    ) -> TabPage {
        let view = cx.new(|cx| RenderedPage::new(&self.worktree, self.path.clone(), source, cx));
        let paces_reads = cx.subscribe(&view, |tab, _, PageBuilt(cost), _| {
            tab.last_read_cost += *cost;
        });
        TabPage {
            view,
            rows,
            _paces_reads: paces_reads,
        }
    }

    /// A Search hit and a Review row's comment name lines, which a page has none of.
    fn forget_what_rows_were_asked_to_show(&mut self) {
        self.go_to = None;
        self.cards.forget_reveal();
    }

    fn take_keyboard_from_undrawn_find(&self, window: &mut Window, cx: &mut Context<FileTab>) {
        let field = self.find_field.as_ref().map(|field| field.focus_handle(cx));
        if field.is_some_and(|field| field.is_focused(window)) {
            window.focus(&self.focus_handle, cx);
        }
    }
}

#[cfg(test)]
mod tests;
