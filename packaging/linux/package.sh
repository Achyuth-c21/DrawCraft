#!/usr/bin/env bash
# Build packages from a single FHS tree. This script never installs anything.
set -euo pipefail
source "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
cd "$ROOT"
formats="tar deb rpm"
bin_dir=""
arch="$(uname -m)"
while (( $# )); do
    case "$1" in
        --formats) formats="$2"; shift 2 ;;
        --bin-dir) bin_dir="$2"; shift 2 ;; # Prebuilt executable pair, including cross builds.
        --arch) arch="$2"; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 2 ;;
    esac
done
case "$arch" in
    x86_64) NFPM_ARCH=amd64; machine='Advanced Micro Devices X86-64' ;;
    aarch64) NFPM_ARCH=arm64; machine='AArch64' ;;
    riscv64) NFPM_ARCH=riscv64; machine='RISC-V' ;;
    *) echo "Unsupported architecture $arch" >&2; exit 1;;
esac
# The full release matrix includes Arch, whose pinned nFPM version drops
# prerelease suffixes. Refuse ambiguous native package versions before building.
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Linux packaging requires a numeric X.Y.Z version" >&2; exit 1; }
export NFPM_ARCH VERSION
if [[ -z "$bin_dir" ]]; then
    # Explicit cross-target binaries must already be built by the cross runner.
    [[ "$arch" == "$(uname -m)" ]] || { echo "Cross packaging requires --bin-dir" >&2; exit 2; }
    cargo build --locked --release -j2 -p drawcraft_app -p drawcraft_cli
    bin_dir="$ROOT/target/release"
fi
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
stage="$work/root"
# Verify both ELF machine headers before packaging, so a host binary can never
# accidentally be published under a cross-architecture filename.
for binary in drawcraft drawcraft-cli; do
    LC_ALL=C readelf -h "$bin_dir/$binary" | grep -F "$machine" >/dev/null
done
install -Dm755 "$bin_dir/drawcraft" "$stage/usr/bin/drawcraft"
# Include the separately built headless executable; no graphical session is needed to invoke it.
install -Dm755 "$bin_dir/drawcraft-cli" "$stage/usr/bin/drawcraft-cli"
install -Dm644 "packaging/linux/$APP_ID.desktop" "$stage/usr/share/applications/$APP_ID.desktop"
install -Dm644 "packaging/linux/$APP_ID.mime.xml" "$stage/usr/share/mime/packages/$APP_ID.xml"
# Application and document icons are distinct entries in the same standard icon tree.
for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 "$ICONS/app-$size.png" "$stage/usr/share/icons/hicolor/${size}x${size}/apps/$APP_ID.png"
    install -Dm644 "$ICONS/document-$size.png" "$stage/usr/share/icons/hicolor/${size}x${size}/mimetypes/application-x-drawcraft.png"
done
install -Dm644 assets/logo/svg/app_icon.svg "$stage/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
install -Dm644 assets/logo/document/document.svg "$stage/usr/share/icons/hicolor/scalable/mimetypes/application-x-drawcraft.svg"
install -Dm644 LICENSE "$stage/usr/share/doc/drawcraft/LICENSE"
install -Dm644 assets/fonts/inter/OFL.txt "$stage/usr/share/doc/drawcraft/OFL-Inter.txt"
# Redistribute the unmodified script face with its required license notice.
install -Dm644 assets/fonts/rouge-script/OFL.txt "$stage/usr/share/doc/drawcraft/OFL-Rouge-Script.txt"
# Preserve each bundled display font's own redistribution license and copyright.
install -Dm644 assets/fonts/agbalumo/OFL.txt "$stage/usr/share/doc/drawcraft/OFL-Agbalumo.txt"
install -Dm644 assets/fonts/chewy/LICENSE.txt "$stage/usr/share/doc/drawcraft/LICENSE-Chewy.txt"
install -Dm644 assets/fonts/chewy/README.md "$stage/usr/share/doc/drawcraft/NOTICE-Chewy.txt"
install -Dm644 assets/fonts/montez/LICENSE.txt "$stage/usr/share/doc/drawcraft/LICENSE-Montez.txt"
install -Dm644 assets/fonts/montez/README.md "$stage/usr/share/doc/drawcraft/NOTICE-Montez.txt"
install -Dm644 assets/fonts/playwrite-es/OFL.txt "$stage/usr/share/doc/drawcraft/OFL-Playwrite-ES.txt"
install -Dm644 packaging/README.md "$stage/usr/share/doc/drawcraft/packaging.md"
# Install the command reference alongside the CLI so terminal agents can learn it offline.
install -Dm644 apps/drawcraft_cli/README.md "$stage/usr/share/doc/drawcraft/CLI.md"
# Derive the runtime floor from the ELF symbols; don't advertise a Fedora build for older glibc.
GLIBC_VERSION="$(readelf --version-info "$stage/usr/bin/drawcraft" "$stage/usr/bin/drawcraft-cli" | grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' | sed 's/GLIBC_//' | sort -V | tail -1)"
test -n "$GLIBC_VERSION"
export GLIBC_VERSION
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$stage/usr/share/applications/$APP_ID.desktop"; fi
sed "s|@STAGE@|$stage|g" packaging/linux/nfpm.yaml > "$work/nfpm.yaml"
for format in $formats; do
    case "$format" in
        tar) tar --numeric-owner --owner=0 --group=0 -C "$stage" -czf "$DIST/drawcraft-$VERSION-linux-$arch.tar.gz" usr ;;
        deb|rpm|archlinux)
            command -v nfpm >/dev/null || { echo "nFPM is required for $format (https://nfpm.goreleaser.com/install/)" >&2; exit 1; }
            extension="$format"
            [[ "$format" != archlinux ]] || extension=pkg.tar.zst
            nfpm package -f "$work/nfpm.yaml" -p "$format" -t "$DIST/drawcraft-$VERSION-linux-$arch.$extension"
            ;;
        appimage) bash packaging/linux/package-appimage.sh "$stage" "$arch" "$DIST/drawcraft-$VERSION-linux-$arch.AppImage" ;;
        *) echo "Unsupported format: $format" >&2; exit 2 ;;
    esac
done
printf 'Built Linux packages: %s\n' "$DIST"
