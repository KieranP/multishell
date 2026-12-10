#!/bin/bash
# Builds the Rust app and saves <out-dir>/window.png, at the Swift baseline's
# 1280x800 points and 2x, and <out-dir>/shell-state.png, whose tab's title and
# Failed dot come from a real zsh through its integration. Run it on the Mac for macOS, and through
# Scripts/linux-run.sh for Linux under Xvfb; out-dir must then be in the checkout.
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <out-dir>" >&2
    exit 64
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
mkdir -p "$1"
out="$(cd "$1" && pwd -P)"
window_size=1280x800
# Room for the 2560x1600 window wherever the X server places it.
xvfb_screen=3200x2000x24
clean_path=/usr/bin:/bin
# Half-second polls before an app that never drew is stopped.
deadline_polls=120

cargo build --manifest-path "$root/Cargo.toml" -p multishell
target_dir="${CARGO_TARGET_DIR:-$root/target}"
case "$target_dir" in
    /*) ;;
    *) target_dir="$PWD/$target_dir" ;;
esac
app="$target_dir/debug/Multishell"

scratch="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rm -rf "$scratch"' EXIT

# The first tab's shell: the Swift terminal shot's git log and prompt, fixed.
shell="$scratch/shell"
cat > "$shell" <<'EOF'
#!/bin/sh
y='\033[33m' r='\033[1;31m' g='\033[1;32m' c='\033[1;36m' gr='\033[31m' o='\033[m'
printf "* ${y}f381362 (${r}origin/fix/parser-crash${y}, ${g}fix/parser-crash${y})${o} Refuse an empty line\r\n"
printf "${gr}|${o} * ${y}0e2b6c1 (${c}HEAD${o} -> ${g}feature/search${y}, ${r}origin/feature/search${y})${o} Add fuzzy search\r\n"
printf "${gr}|${o} * ${y}63f187a (${r}origin/main${y}, ${g}release/1.0${y}, ${g}main${y})${o} Add the command line tool\r\n"
printf "${gr}|/${o}\r\n"
printf "* ${y}b0f2322${o} Document the widget format\r\n"
printf "* ${y}c62780b${o} Add the parser\r\n"
printf "* ${y}28c23bb${o} Start the widget crate\r\n"
printf 'widgets-search $ '
exec sleep 600
EOF
chmod +x "$shell"

# A zsh that types `false` at its first prompt, as a user would, so the
# integration's marks fail the command and its precmd titles the tab.
zsh_home="$scratch/zsh-home"
mkdir -p "$zsh_home"
cat > "$zsh_home/.zshrc" <<'EOF'
PS1='widgets-search $ '
autoload -Uz add-zle-hook-widget
_shot_types_false_once() {
  add-zle-hook-widget -d line-init _shot_types_false_once
  zle -U $'false\n'
}
add-zle-hook-widget line-init _shot_types_false_once
EOF

run_until_quit() {
    "$@" &
    local pid=$!
    local polls=0
    while kill -0 "$pid" 2> /dev/null; do
        if [ $polls -ge $deadline_polls ]; then
            echo "the app did not quit within $((deadline_polls / 2))s; stopping it" >&2
            kill "$pid" 2> /dev/null || true
            break
        fi
        sleep 0.5
        polls=$((polls + 1))
    done
    wait "$pid" || true
}

# shoot <png> <home> <shell>: the app's first frame after its shell settles.
shoot() {
    local shot="$1" home="$2" login_shell="$3"
    rm -f "$shot"
    case "$(uname -s)" in
        Darwin)
            run_until_quit env -i HOME="$home" ZDOTDIR="$home" HISTFILE= PATH="$clean_path" \
                SHELL="$login_shell" MULTISHELL_WINDOW_SIZE="$window_size" \
                MULTISHELL_SCREENSHOT="$shot" "$app"
            ;;
        Linux)
            # Without Composite, GPUI takes a 24-bit visual: lavapipe's frames in a
            # 32-bit one read back black. A window that leaves the screen fails GetImage.
            run_until_quit xvfb-run -a -s "-screen 0 $xvfb_screen -extension COMPOSITE" sh -c '
                exec env -i HOME="$1" ZDOTDIR="$1" HISTFILE= PATH="$2" DISPLAY="$DISPLAY" \
                    XAUTHORITY="$XAUTHORITY" GPUI_X11_SCALE_FACTOR=2 SHELL="$6" \
                    MULTISHELL_WINDOW_SIZE="$3" MULTISHELL_SCREENSHOT="$4" "$5"
            ' sh "$home" "$clean_path" "$window_size" "$shot" "$app" "$login_shell"
            ;;
        *)
            echo "no screenshot for $(uname -s)" >&2
            exit 1
            ;;
    esac
        if [ ! -s "$shot" ]; then
        echo "the app saved no screenshot at $shot" >&2
        exit 1
    fi
    echo "$shot"
}

shoot "$out/window.png" "$scratch" "$shell"
shoot "$out/shell-state.png" "$zsh_home" "$(command -v zsh)"
