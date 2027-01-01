#!/usr/bin/env bash
# Repackage the verified native tarball inside the Freedesktop runtime on CI.
# The sandbox includes both executables and uses portals for other files.
set -euo pipefail
archive="$(realpath "${1:?native tar.gz}")"
out="$(realpath -m "${2:?output flatpak}")"
# Derive the expected app version from the verified input archive.
filename=$(basename "$archive")
[[ "$filename" =~ ^drawcraft-([0-9]+\.[0-9]+\.[0-9]+)-linux-(x86_64|aarch64)\.tar\.gz$ ]]
version="${BASH_REMATCH[1]}"
[[ "$(basename "$out")" == "${filename%.tar.gz}.flatpak" ]]
id=com.github.achyuth_c21.drawcraft
runtime=26.08
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak --user install --noninteractive -y flathub "org.freedesktop.Platform//$runtime" "org.freedesktop.Sdk//$runtime"
flatpak build-init "$work/app" "$id" org.freedesktop.Sdk org.freedesktop.Platform "$runtime"
tar -xzf "$archive" -C "$work"
# /app is Flatpak's equivalent of the native staged /usr tree.
cp -a "$work/usr/." "$work/app/files/"
# The x86-64 Flatpak icon validator rejected the scalable SVG while accepting
# the native PNG icon set. Export the existing PNGs only inside this bundle.
rm -f "$work/app/files/share/icons/hicolor/scalable/apps/$id.svg"
flatpak build-finish "$work/app" --command=drawcraft \
    --socket=wayland --socket=fallback-x11 --share=ipc --device=dri \
    --filesystem=xdg-documents --filesystem=xdg-download --filesystem=xdg-pictures
flatpak build-export "$work/repo" "$work/app" stable
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo "$work/repo" "$out" "$id" stable
# Install and smoke-test on the disposable hosted runner, not the user's laptop.
flatpak --user install --noninteractive -y --bundle "$out"
flatpak run --command=drawcraft "$id" --version | grep -Fx "DrawCraft $version"
flatpak run --command=drawcraft-cli "$id" --version | grep -Fx "drawcraft-cli $version"
flatpak run --command=sh "$id" -c 'drawcraft-cli new /tmp/drawcraft-bundle-test.drawcraft && drawcraft-cli inspect /tmp/drawcraft-bundle-test.drawcraft' | grep -Fx 'objects=0'
