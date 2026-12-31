# shellcheck shell=bash
# Sourced: whether the app's Files pane is open, opening it, showing one of its pages and hiding
# it. The caller defines ms.

# Each show of a service page reads the checks and jobs again, stand-in or not: 3 s caught every
# pull request page still reading, 8 s drew it whole.
service_read=8

panel_is_open() {
    ms config global set filesPanelMode files
    ms files list > /dev/null 2>&1
}

open_panel() {
    panel_is_open || ms ui menu "View > Files Pane"
}

show_panel_page() {
    open_panel
    ms config global set filesPanelMode "$1"
}

# show_service_page <pull-request|ci> <worktree>: returns once the page has read.
show_service_page() {
    ms ui show "$1" "$2"
    sleep "$service_read"
}

hide_panel() {
    if panel_is_open; then ms ui menu "View > Files Pane"; fi
}
