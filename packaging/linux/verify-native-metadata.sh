#!/usr/bin/env bash
# Verify actual native package metadata against Cargo and the nFPM config.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
version=$(python3 -c 'import sys,tomllib; print(tomllib.load(open(sys.argv[1],"rb"))["workspace"]["package"]["version"])' "$root/Cargo.toml")
revision=$(awk '$1 == "release:" {print $2}' "$root/packaging/linux/nfpm.yaml")
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ && "$revision" =~ ^[1-9][0-9]*$ ]]
dir="${1:?package directory}"
arch="${2:?architecture}"
case "$arch" in x86_64) deb_arch=amd64;; aarch64) deb_arch=arm64;; riscv64) deb_arch=riscv64;; *) exit 2;; esac
prefix="$dir/drawcraft-$version-linux-$arch"
[[ "$(dpkg-deb -f "$prefix.deb" Package)" == drawcraft ]]
[[ "$(dpkg-deb -f "$prefix.deb" Version)" == "$version-$revision" ]]
[[ "$(dpkg-deb -f "$prefix.deb" Architecture)" == "$deb_arch" ]]
[[ "$(rpm -qp --qf '%{NAME} %{VERSION}-%{RELEASE} %{ARCH}' "$prefix.rpm")" == "drawcraft $version-$revision $arch" ]]
if [[ "$arch" != riscv64 ]]; then
    info=$(tar --zstd -xOf "$prefix.pkg.tar.zst" .PKGINFO)
    grep -Fx 'pkgname = drawcraft' <<<"$info"
    grep -Fx "pkgver = $version-$revision" <<<"$info"
    grep -Fx "arch = $arch" <<<"$info"
fi
echo "Native package metadata matches DrawCraft $version-$revision ($arch)."
