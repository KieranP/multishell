//! The field the magnifier opens over the project list, whose text says which
//! rows show. See docs/design/worktrees/sidebar.md.

use gpui::{Context, Entity, Window, div, prelude::*, px};
use multishell_ui::appearance::Appearance;
use multishell_ui::components::field_well::{FieldWell, FieldWellColors, field_well};
use multishell_ui::components::text_field::{TextField, TextFieldEvent, recolor_with_theme};
use multishell_ui::metrics::{Metrics, SIDEBAR_LIST_SIDE_INSET};
use multishell_ui::theme::{InterfaceSection, Theme};

use super::{FilterField, Sidebar, SidebarEvent, field_colors};
use crate::words::t;

impl Sidebar {
    #[cfg(test)]
    pub(crate) fn open_filter_for_test(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        self.toggle_filter(window, cx);
    }

    #[cfg(test)]
    pub(crate) fn filter_text_for_test(&self) -> &str {
        &self.listing.filter_text
    }

    /// The magnifier: the field up with the keyboard in it, or closed.
    pub(super) fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        if self.filter_field.is_some() {
            self.close_filter(cx);
        } else {
            self.filter_projects(window, cx);
        }
    }

    /// Filter Projects: the field up with the keyboard in it, its text kept.
    pub(crate) fn filter_projects(&mut self, window: &mut Window, cx: &mut Context<Sidebar>) {
        let field = self.open_filter_field(window, cx);
        field.update(cx, |field, cx| field.take_keyboard(window, cx));
    }

    pub(super) fn open_filter_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Sidebar>,
    ) -> Entity<TextField> {
        if let Some(filter) = &self.filter_field {
            return filter.field.clone();
        }
        let colors = field_colors(cx.global::<Appearance>().theme);
        let field = cx.new(|cx| {
            TextField::new(colors, window, cx).with_placeholder(t!("sidebar-filter").into())
        });
        let events = cx.subscribe(&field, |sidebar, _, event, cx| match event {
            TextFieldEvent::Changed(text) => {
                sidebar.listing.set_filter_text(text.clone());
                sidebar.listing_changed(cx);
            }
            TextFieldEvent::Cancel => sidebar.close_filter(cx),
            TextFieldEvent::Commit(_) => {}
        });
        let theme_changes = recolor_with_theme(&field, field_colors, cx);
        self.filter_field = Some(FilterField {
            field: field.clone(),
            _heard: [events, theme_changes],
        });
        cx.notify();
        field
    }

    /// Closing clears the text, so no row is missing with nothing saying why.
    pub(super) fn close_filter(&mut self, cx: &mut Context<Sidebar>) {
        self.filter_field = None;
        self.listing.set_filter_text(String::new());
        cx.emit(SidebarEvent::ReturnKeyboard);
        self.listing_changed(cx);
    }

    /// The filter's field, in a well under the header while it is up.
    pub(super) fn filter_well(
        &self,
        theme: &Theme,
        metrics: Metrics,
    ) -> Option<impl IntoElement + use<>> {
        let filter = self.filter_field.as_ref()?;
        let well = FieldWell {
            field: filter.field.clone(),
            leading_glyph: None,
            clear_label: self
                .listing
                .is_filtering()
                .then(|| t!("sidebar-clear-filter").into()),
            clear_takes_keyboard: true,
            accessories: Vec::new(),
            text_size: metrics.secondary(),
        };
        let colors = FieldWellColors::of(theme, InterfaceSection::ProjectsPanel);
        Some(
            div()
                .flex_none()
                .px(px(SIDEBAR_LIST_SIDE_INSET))
                .child(field_well("clear-filter", well, colors, metrics)),
        )
    }
}
