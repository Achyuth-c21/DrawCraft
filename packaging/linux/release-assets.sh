#!/usr/bin/env bash
# Validate the exact distribution set at collection and again before release.
set -euo pipefail
mode="${1:?collect or verify}"
version="${2:?Cargo version}"
dir="${3:?artifact directory}"
# nFPM 2.49.2 drops prerelease suffixes from Arch's package version.
# The complete Linux release matrix currently supports numeric versions only.
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Unsupported full-matrix release version: $version" >&2; exit 1; }
export LC_ALL=C
cd "$dir"
shopt -s nullglob
expected=()
for arch in x86_64 aarch64; do
    for format in deb rpm tar.gz pkg.tar.zst AppImage AppImage.zsync flatpak; do
        expected+=("drawcraft-$version-linux-$arch.$format")
    done
done
for format in deb rpm tar.gz; do
    expected+=("drawcraft-$version-linux-riscv64.$format")
done
actual=(drawcraft-*)
# Compare names, not just the number of matching files; duplicates and rogue
# packages must never become part of the newly generated manifest.
diff -u <(printf '%s\n' "${expected[@]}" | sort) <(printf '%s\n' "${actual[@]}")
for asset in "${actual[@]}"; do
    [[ -f "$asset" && ! -L "$asset" && -s "$asset" ]]
done
case "$mode" in
    collect)
        manifests=(SHA256SUMS-linux-x86_64.txt SHA256SUMS-linux-aarch64.txt SHA256SUMS-linux-riscv64.txt SHA256SUMS-flatpak-x86_64.txt SHA256SUMS-flatpak-aarch64.txt)
        for manifest in "${manifests[@]}"; do sha256sum --strict -c "$manifest"; done
        sha256sum "${actual[@]}" > SHA256SUMS.txt
        # Each installer must be present exactly once in a producer manifest.
        diff -u <(sort -k2 SHA256SUMS.txt) <(cat "${manifests[@]}" | sed 's/  \.\//  /' | sort -k2)
        ;;
    verify)
        sha256sum "${actual[@]}" | cmp - SHA256SUMS.txt
        ;;
    *) echo "Unknown mode: $mode" >&2; exit 2 ;;
esac
