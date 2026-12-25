#!/bin/bash
# Saves <out-dir>/window.png, fixture.sh's project and a git log, and shell-state.png, whose title
# and Failed dot a real zsh gives. For Linux use scripts/linux-run.sh, out-dir in the checkout.
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <out-dir>" >&2
    exit 64
fi

# Room for the 2560x1600 window wherever the X server places it.
xvfb_screen=3200x2000x24
if [ "$(uname -s)" = Linux ] && [ -z "${SHOOTS_ON_XVFB:-}" ]; then
    # Without Composite, GPUI takes a 24-bit visual: lavapipe's frames in a
    # 32-bit one read back black. A window that leaves the screen fails GetImage.
    SHOOTS_ON_XVFB=1 exec xvfb-run -a -s "-screen 0 $xvfb_screen -extension COMPOSITE" \
        bash "${BASH_SOURCE[0]}" "$@"
fi

. "$(dirname "${BASH_SOURCE[0]}")/scratch-app.sh"
mkdir -p "$1"
out="$(cd "$1" && pwd -P)"
window_size=1280x800
build_debug_app

# A link of this run's own, so capture.sh's fixture keeps /tmp/mss.
"$root/scripts/screenshots/fixture.sh" "$scratch/fixture" "$scratch/f"
fixture="$scratch/f"
home="$fixture/home"

# A zsh that types `false` at its first prompt, as a user would, so the
# integration's marks fail the command and its precmd titles the tab.
cat > "$home/.zshrc" <<'EOF'
PS1='widgets-search $ '
autoload -Uz add-zle-hook-widget
_shot_types_false_once() {
  add-zle-hook-widget -d line-init _shot_types_false_once
  zle -U $'false\n'
}
add-zle-hook-widget line-init _shot_types_false_once
EOF

# Its arguments are optional, and this script's are not for it.
# shellcheck disable=SC2119
launch
ms config global set opensTerminalOnSelect false
ms config global set defaultShell "$home/bin/tab/sh"
add_projects
worktree="$(worktree_on_branch feature/search)"
ms worktrees select "$worktree"

log_pane="$(open_tab "$worktree" -- git log --graph --oneline --decorate --all)"
ms panes wait "$log_pane" --text 'widgets-search [$]' > /dev/null
shoot "$out/window.png"

ms config global set defaultShell "$(command -v zsh)"
zsh_pane="$(open_tab "$worktree")"
ms panes wait "$zsh_pane" --state error > /dev/null
shoot "$out/shell-state.png"
