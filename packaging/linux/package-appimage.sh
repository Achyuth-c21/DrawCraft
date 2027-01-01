#!/usr/bin/env bash
# Native portable AppImage from the same staged tree as RPM/DEB/Arch.
# Pinned tool/runtime digests were checked against the official release assets.
set -euo pipefail
stage="$(realpath "${1:?staged FHS tree}")"
arch="${2:?architecture}"
: "${VERSION:?Cargo version}"
out="$(realpath -m "${3:?output AppImage}")"
case "$arch" in
    x86_64)
        tool_sha=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
        runtime_sha=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
    aarch64)
        tool_sha=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
        runtime_sha=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
    *) echo "AppImage is supported only on native x86-64 and ARM64" >&2; exit 2 ;;
esac
[[ "$(uname -m)" == "$arch" ]]
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
id=com.github.achyuth_c21.drawcraft
dir="$work/DrawCraft.AppDir"
mkdir -p "$dir"
cp -a "$stage/usr" "$dir/"
# The portable launcher should not install or overwrite user desktop entries.
cat > "$dir/AppRun" <<'APP'
#!/bin/sh
set -eu
root="$(dirname "$(readlink -f "$0")")"
if [ "${1:-}" = cli ]; then
    shift
    exec "$root/usr/bin/drawcraft-cli" "$@"
fi
exec "$root/usr/bin/drawcraft" "$@"
APP
chmod 755 "$dir/AppRun"
cp "$stage/usr/share/applications/$id.desktop" "$dir/$id.desktop"
cp "$stage/usr/share/icons/hicolor/256x256/apps/$id.png" "$dir/$id.png"
ln -s "$id.png" "$dir/.DirIcon"
curl --proto '=https' -fLsS --retry 3 "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage" -o "$work/tool.AppImage"
curl --proto '=https' -fLsS --retry 3 "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$arch" -o "$work/runtime"
printf '%s  %s\n' "$tool_sha" "$work/tool.AppImage" "$runtime_sha" "$work/runtime" | sha256sum -c -
chmod 755 "$work/tool.AppImage"
# Extract-and-run avoids a FUSE dependency on hosted CI. Update metadata names
# the actual DrawCraft release asset and generates the matching zsync file.
(
    cd "$(dirname "$out")"
    ARCH="$arch" APPIMAGE_EXTRACT_AND_RUN=1 "$work/tool.AppImage" --no-appstream \
        --runtime-file "$work/runtime" \
        -u "gh-releases-zsync|Achyuth-c21|DrawCraft|latest|drawcraft-*-linux-$arch.AppImage.zsync" \
        "$dir" "$out"
)
test -s "$out"
test -s "$out.zsync"
# Smoke-test both bundled binaries on the native runner without GUI or installation.
APPIMAGE_EXTRACT_AND_RUN=1 "$out" --version | grep -Fx "DrawCraft $VERSION"
APPIMAGE_EXTRACT_AND_RUN=1 "$out" cli --version | grep -Fx "drawcraft-cli $VERSION"
APPIMAGE_EXTRACT_AND_RUN=1 "$out" cli new "$work/portable-test.drawcraft"
APPIMAGE_EXTRACT_AND_RUN=1 "$out" cli inspect "$work/portable-test.drawcraft" | grep -Fx 'objects=0'
