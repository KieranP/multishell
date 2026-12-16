#!/bin/bash
# The Linux build's folder, laid out as a prefix is, and its install. Sourced after
# build-lib.sh by make-app.sh; the choices are in build/building-locally.md.

LINUX_APP_ID="multishell"

# The desktop entry's name and the window's app id, which a desktop matches.
linux_app_id() {
    printf %s "$LINUX_APP_ID"
    debug_suffix "$@"
}

# Two entries named alike are told apart in no menu.
linux_app_name() {
    local config="$1" variant="$2"
    printf Multishell
    [ "$config" != release ] || return 0
    printf ' (debug%s)' "${variant:+ $(portable_variant "$variant")}"
}

# Cargo's own choice, as a checkout shared with a container keeps a target per system.
linux_target_folder() {
    local root="$1" asked="${CARGO_TARGET_DIR:-target}"
    case "$asked" in
        /*) printf %s "$asked" ;;
        *) printf %s "$root/$asked" ;;
    esac
}

# A path as Exec takes one: quoted for its own grammar, then for the file's,
# where a percent sign starts a field code.
desktop_exec_word() {
    printf '"%s"' "$(printf %s "$1" | sed -e 's/[\\"`$]/\\&/g' -e 's/\\/\\\\/g' -e 's/%/%%/g')"
}

# Whole and then renamed, as a desktop reads the folder whenever it changes.
write_desktop_entry() {
    local root="$1" prefix="$2" id="$3" name="$4"
    local entry="$prefix/share/applications/$id.desktop"
    mkdir -p "$(dirname "$entry")"
    render_template "$root/Resources/multishell.desktop.in" \
        @ID@ "$id" \
        @NAME@ "$name" \
        @EXECUTABLE@ "$(desktop_exec_word "$prefix/libexec/multishell/Multishell")" \
        > "$entry.new"
    chmod 644 "$entry.new"
    mv -f "$entry.new" "$entry"
}

assemble_linux_layout() {
    local root="$1" built="$2" crates="$3" layout="$4" id="$5" name="$6"
    local icons="$layout/share/icons/hicolor/256x256/apps"
    rm -rf "$layout"
    mkdir -p "$layout/bin" "$layout/libexec/multishell" "$icons"
    cp "$built/Multishell" "$built/multishell-cli" "$layout/libexec/multishell/"
    ln -s ../libexec/multishell/multishell-cli "$layout/bin/multishell"
    cp "$root/Resources/icon-256.png" "$icons/$id.png"
    copy_licences "$root" "$crates" "$layout/share/licenses/multishell"
    write_desktop_entry "$root" "$layout" "$id" "$name"
}

# The app's own folders are replaced whole, and the files in shared ones alone.
install_linux_layout() {
    local root="$1" layout="$2" prefix="$3" id="$4" name="$5"
    local icons="share/icons/hicolor"
    [[ "$prefix" = /* ]] || die "error: the prefix must be a whole path, not '$prefix'"
    mkdir -p "$prefix/bin" "$prefix/libexec" "$prefix/share/licenses" "$prefix/$icons/256x256/apps"
    install_folder "$layout/libexec/multishell" "$prefix/libexec"
    install_folder "$layout/share/licenses/multishell" "$prefix/share/licenses"
    ln -sfn ../libexec/multishell/multishell-cli "$prefix/bin/multishell"
    install -m 644 "$layout/$icons/256x256/apps/$id.png" "$prefix/$icons/256x256/apps/$id.png"
    # GTK trusts an icon cache until the theme's own folder is newer.
    touch "$prefix/$icons"
    write_desktop_entry "$root" "$prefix" "$id" "$name"
}
