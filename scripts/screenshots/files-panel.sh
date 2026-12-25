# shellcheck shell=bash
# Sourced: whether the app's Files pane is open, opening it and hiding it. The caller defines ms.

panel_is_open() {
    ms config global set filesPanelMode files
    ms files list > /dev/null 2>&1
}

open_panel() {
    panel_is_open || ms ui menu "View > Files Pane"
}

hide_panel() {
    if panel_is_open; then ms ui menu "View > Files Pane"; fi
}
