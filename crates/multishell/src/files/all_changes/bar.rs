//! The All changes tab's bar: its title, the files and lines changed, the step
//! buttons, the switches and the menu it ends in.

use gpui::{Context, Div, FontWeight, IntoElement, div, prelude::*};
use multishell_core::model::settings::{ChangeScope, FileTabLayout};
use multishell_ui::components::context_menu::{ContextMenuItem, dismissing};
use multishell_ui::components::glyph_button::{GlyphButtonColors, glyph_menu_button};
use multishell_ui::components::screen_reader::ScreenReaderText;
use multishell_ui::components::spacer::spacer;
use multishell_ui::icons::Icon;
use multishell_ui::metrics::Metrics;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, Theme};

use super::super::bar_menu::open_menu;
use super::super::bar_options::switch_segments;
use super::super::bar_parts::{
    SPACER_WIDTH, bar_line_counts, empty_bar, layout_switch, offers_change_scope, scope_switch,
    step_buttons,
};
use super::AllChangesTab;
use crate::words::t;

impl AllChangesTab {
    pub(super) fn bar(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<AllChangesTab>,
    ) -> impl IntoElement + use<> {
        let color = |key| theme.interface_color(key, InterfaceSection::FileTab);
        let counts = self.counts();
        let lit_arrows = self.lit_arrows();
        let entity = cx.entity();
        empty_bar(theme, metrics)
            .whitespace_nowrap()
            .child(
                div()
                    .id("all-changes-title")
                    .debug_selector(|| "all-changes-title".to_owned())
                    .reads_as(t!("all-changes-title"))
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(InterfaceColorKey::Text))
                    .child(t!("all-changes-title")),
            )
            .when(self.has_listed, |bar| {
                let count = t!("all-changes-file-count", count = self.files.len());
                bar.child(
                    div()
                        .id("all-changes-file-count")
                        .debug_selector(|| "all-changes-file-count".to_owned())
                        .reads_as(count.clone())
                        .min_w_0()
                        .truncate()
                        .text_color(color(InterfaceColorKey::TextTertiary))
                        .child(count),
                )
            })
            .when(!counts.is_empty(), |bar| {
                bar.child(bar_line_counts(counts, false, theme, metrics))
            })
            .child(spacer(SPACER_WIDTH))
            .when(self.has_change_to_step_to(), |bar| {
                bar.child(step_buttons(
                    lit_arrows,
                    theme,
                    metrics,
                    move |direction, cx| {
                        entity.update(cx, |view, cx| view.step_change(direction, cx));
                    },
                ))
            })
            .when(offers_change_scope(&self.worktree, cx), |bar| {
                bar.child(scope_switch(
                    switch_segments::<ChangeScope>(cx),
                    theme,
                    metrics,
                ))
            })
            .child(layout_switch(
                switch_segments::<FileTabLayout>(cx),
                theme,
                metrics,
            ))
            .child(glyph_menu_button(
                "all-changes-actions",
                Icon::EllipsisCircle,
                t!("all-changes-actions"),
                self.bar_menu.is_some(),
                GlyphButtonColors::of(theme, InterfaceSection::FileTab),
                cx.listener(|view, _, _, cx| view.toggle_bar_menu(cx)),
            ))
    }

    pub(super) fn bar_menu(
        &self,
        theme: &Theme,
        metrics: Metrics,
        cx: &mut Context<AllChangesTab>,
    ) -> Option<Div> {
        let open = self.bar_menu?;
        let label = if self.expands_all() {
            t!("all-changes-expand-all")
        } else {
            t!("all-changes-collapse-all")
        };
        let toggle = ContextMenuItem::new(
            label,
            cx.listener(|view, _, _, cx| view.toggle_every_file_collapsed(cx)),
        )
        .disabled(self.files.is_empty());
        let dismiss = dismissing(open, |view: &mut AllChangesTab| &mut view.bar_menu, cx);
        Some(open_menu(vec![toggle], 0, theme, metrics, dismiss))
    }
}
