#!/bin/sh
# Regenerates the screenshots in docs/assets from a debug build.
#
#   tools/shots/shots.sh            # or: make shots
#
# Each shot runs Lucent on a 2x virtual display (Xvfb, GDK_SCALE=2), in its
# own D-Bus session so it never talks to a Lucent you have open, with a
# throwaway home holding tools/shots/notes. LUCENT_SCRIPT, which only debug
# builds read, drives it. frame.py then rounds and shadows the raw shots.
#
# Needs xvfb-run, dbus-run-session, xdotool and Python 3 with Pillow
# (with WebP support).
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT INT TERM
mkdir -p "$work/raw" "$work/home/Notes" "$work/cfg/lucent" "$work/cache"
cp "$root"/tools/shots/notes/*.md "$work/home/Notes/"
note="$work/home/Notes/queueing.md"
raw="$work/raw"

cargo build --quiet --manifest-path "$root/Cargo.toml"
bin="$root/target/debug/lucent"

# shot STYLE MODE PALETTE WIDTHxHEIGHT STEPS
shot() {
    printf '{"style":"%s","mode":"%s","palette":"%s","width":%s,"height":%s,"welcomed":true}\n' \
        "$1" "$2" "$3" "${4%x*}" "${4#*x}" >"$work/cfg/lucent/settings.json"
    HOME="$work/home" XDG_CONFIG_HOME="$work/cfg" XDG_CACHE_HOME="$work/cache" \
        GDK_BACKEND=x11 GDK_SCALE=2 WEBKIT_DISABLE_DMABUF_RENDERER=1 \
        LUCENT_SCRIPT="sleep 1500; open $note; sleep 3500; $5; quit" \
        timeout 90 dbus-run-session -- xvfb-run -a -s "-screen 0 3200x2000x24" "$bin" 2>&1 |
        grep -E '^shot ' || true
}

shot dark write adwaita 1180x960 "goto 1; sleep 1500; shot $raw/hero-dark.png; \
    action win.toggle-sidebar; sleep 800; shot $raw/sidebar-dark.png"
# Short, so the page ends above the diagram, which scrolls sideways when wider than the column.
# Lucent never starts in Preview, so switch to it.
shot dark write adwaita 1180x700 "action win.mode-4; sleep 2500; shot $raw/preview-dark.png"
shot light write adwaita 1180x960 "goto 1; sleep 1500; shot $raw/hero-light.png"
shot dark split adwaita 1180x780 "sleep 1000; goto 1; sleep 1500; shot $raw/split-dark.png"
shot light split adwaita 1180x780 "sleep 1000; goto 1; sleep 1500; shot $raw/split-light.png"
shot dark source adwaita 1000x640 "vim on; sleep 600; goto 2; sleep 300; key colon w; sleep 800; shot $raw/vim-dark.png"
for scheme in adwaita catppuccin rose-pine tokyo-night gruvbox solarized; do
    shot dark write "$scheme" 960x600 "goto 36; sleep 300; scroll 22; sleep 1200; shot $raw/scheme-$scheme.png"
done

python3 -I "$root/tools/shots/frame.py" "$raw" "$root/docs/assets"
