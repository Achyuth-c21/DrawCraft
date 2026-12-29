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
desktop-file-validate "$XDG_DATA_HOME/applications/com.github.achyuth_c21.drawcraft.desktop"
update-desktop-database "$XDG_DATA_HOME/applications"
update-mime-database "$XDG_DATA_HOME/mime"
printf '%s\n' '{"format":"drawcraft","version":1,"scene":{"shapes":[],"bends":{},"pen_strokes":{},"texts":{},"images":{},"tables":{},"next_id":0}}' > "$work/Valid drawing.drawcraft"
cp "$work/Valid drawing.drawcraft" "$work/ordinary.json"
info="$(gio info -a standard::content-type,standard::icon "$work/Valid drawing.drawcraft")"
grep -F 'standard::content-type: application/x-drawcraft' <<<"$info"
grep -F 'standard::icon: application-x-drawcraft' <<<"$info"
gio info -a standard::content-type "$work/ordinary.json" | grep -F 'standard::content-type: application/json'
gio mime application/x-drawcraft | grep -F 'com.github.achyuth_c21.drawcraft.desktop'
test -x "$work/usr/bin/drawcraft"
test -s "$XDG_DATA_HOME/icons/hicolor/scalable/mimetypes/application-x-drawcraft.svg"
test -s "$XDG_DATA_HOME/icons/hicolor/scalable/apps/com.github.achyuth_c21.drawcraft.svg"
echo 'Native icon, file type, desktop handler and JSON isolation verified.'
