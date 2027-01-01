#!/usr/bin/env bash
# Check actual package contents in isolated XDG data paths, never the user's real system.
set -euo pipefail
archive="$(realpath "${1:?usage: verify.sh package.tar.gz}")"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tar -xzf "$archive" -C "$work"
export XDG_DATA_HOME="$work/usr/share"
export XDG_CONFIG_HOME="$work/config"
export PATH="$work/usr/bin:$PATH"
mkdir -p "$XDG_CONFIG_HOME"
# Native runs use the extracted executable directly; RISC-V uses the explicitly
# configured QEMU interpreter. Never accidentally resolve a host binary on PATH.
runner=()
if [[ -n "${DRAWCRAFT_VERIFY_EMULATOR:-}" ]]; then runner=("$DRAWCRAFT_VERIFY_EMULATOR"); fi
run_binary() {
    local binary="$1"
    shift
    env -u DISPLAY -u WAYLAND_DISPLAY -u WAYLAND_SOCKET "${runner[@]}" "$work/usr/bin/$binary" "$@"
}
desktop-file-validate "$XDG_DATA_HOME/applications/com.github.achyuth_c21.drawcraft.desktop"
update-desktop-database "$XDG_DATA_HOME/applications"
update-mime-database "$XDG_DATA_HOME/mime"
# Encode a minimal valid native CBOR envelope. Explicit bytes avoid a Python dependency on CBOR.
python3 - "$work/Valid drawing.drawcraft" <<'PYFIX'
import sys
from pathlib import Path
def text(s):
    b=s.encode()
    assert len(b)<24
    return bytes([0x60+len(b)])+b
def mapping(items):
    return bytes([0xa0+len(items)])+b"".join(text(k)+v for k,v in items)
scene=mapping([("shapes",b"\x80"),("bends",b"\xa0"),("pen_strokes",b"\xa0"),
               ("texts",b"\xa0"),("images",b"\xa0"),("tables",b"\xa0"),("next_id",b"\x00")])
Path(sys.argv[1]).write_bytes(b"DRAWCBR\0"+mapping([("format",text("drawcraft")),("version",b"\x01"),("scene",scene)]))
PYFIX
printf '%s\n' '{"ordinary":true}' > "$work/ordinary.json"
info="$(gio info -a standard::content-type,standard::icon "$work/Valid drawing.drawcraft")"
grep -F 'standard::content-type: application/x-drawcraft' <<<"$info"
grep -F 'standard::icon: application-x-drawcraft' <<<"$info"
gio info -a standard::content-type "$work/ordinary.json" | grep -F 'standard::content-type: application/json'
gio mime application/x-drawcraft | grep -F 'com.github.achyuth_c21.drawcraft.desktop'
test -x "$work/usr/bin/drawcraft"
# Information flags must exit without a display and match the version in the
# numeric release archive name. This prevents publishing stale binaries under a new tag.
filename=$(basename "$archive")
[[ "$filename" =~ ^drawcraft-([0-9]+\.[0-9]+\.[0-9]+)-linux-(x86_64|aarch64|riscv64)\.tar\.gz$ ]]
version="${BASH_REMATCH[1]}"
run_binary drawcraft --version | grep -Fx "DrawCraft $version"
run_binary drawcraft-cli --version | grep -Fx "drawcraft-cli $version"
run_binary drawcraft --help | grep -F 'drawcraft-cli --help'
test -s "$XDG_DATA_HOME/doc/drawcraft/CLI.md"
# Exercise the packaged CLI without a graphical session, and check the actual CBOR output.
test -x "$work/usr/bin/drawcraft-cli"
run_binary drawcraft-cli new "$work/cli-test.drawcraft"
run_binary drawcraft-cli inspect "$work/cli-test.drawcraft" | grep -Fx 'objects=0'
run_binary drawcraft-cli inspect "$work/Valid drawing.drawcraft" | grep -Fx 'objects=0'
test -s "$XDG_DATA_HOME/icons/hicolor/scalable/mimetypes/application-x-drawcraft.svg"
test -s "$XDG_DATA_HOME/icons/hicolor/scalable/apps/com.github.achyuth_c21.drawcraft.svg"
echo 'Native icon, file type, desktop handler and JSON isolation verified.'
