#!/bin/bash
# Builds the Rust app and saves <out-dir>/window.png, at the Swift baseline's
# 1280x800 points and 2x. Run it on the Mac for macOS, and through
# Scripts/linux-run.sh for Linux under Xvfb; out-dir must then be in the checkout.
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <out-dir>" >&2
    exit 64
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
mkdir -p "$1"
out="$(cd "$1" && pwd -P)"
shot="$out/window.png"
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

scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
rm -f "$shot"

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

case "$(uname -s)" in
    Darwin)
        run_until_quit env -i HOME="$scratch" HISTFILE= PATH="$clean_path" \
            MULTISHELL_WINDOW_SIZE="$window_size" MULTISHELL_SCREENSHOT="$shot" "$app"
        ;;
    Linux)
        # Without Composite, GPUI takes a 24-bit visual: lavapipe's frames in a
        # 32-bit one read back black. A window that leaves the screen fails GetImage.
        run_until_quit xvfb-run -a -s "-screen 0 $xvfb_screen -extension COMPOSITE" sh -c '
            exec env -i HOME="$1" HISTFILE= PATH="$2" DISPLAY="$DISPLAY" \
                XAUTHORITY="$XAUTHORITY" GPUI_X11_SCALE_FACTOR=2 \
                MULTISHELL_WINDOW_SIZE="$3" MULTISHELL_SCREENSHOT="$4" "$5"
        ' sh "$scratch" "$clean_path" "$window_size" "$shot" "$app"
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
