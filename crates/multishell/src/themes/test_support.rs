use gpui::{Hsla, VisualTestContext};
use multishell_ui::appearance::Appearance;
use multishell_ui::theme::{InterfaceColorKey, InterfaceSection, base_theme};

fn selection_color(section: InterfaceSection, cx: &mut VisualTestContext) -> Hsla {
    cx.update(|_, cx| {
        let theme = cx.global::<Appearance>().theme;
        theme.interface_color(InterfaceColorKey::SelectionBackground, section)
    })
}

fn is_painted(color: Hsla, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.update(|window, _| {
        let quads = window.painted_quads();
        quads.iter().any(|quad| quad.background == color.into())
    })
}

/// The window drawn has a field in `section` with the keyboard and its text
/// selected, whose colour nothing else drawn holds on to.
pub(crate) fn assert_focused_field_takes_a_chosen_theme(
    section: InterfaceSection,
    cx: &mut VisualTestContext,
) {
    let before = selection_color(section, cx);
    assert!(is_painted(before, cx));

    cx.update(|_, cx| {
        cx.global_mut::<Appearance>().theme = base_theme(false);
        cx.refresh_windows();
    });

    let after = selection_color(section, cx);
    assert_ne!(after, before);
    assert!(is_painted(after, cx));
    assert!(!is_painted(before, cx));
}
