# Linux desktop packages

The Linux packaging follows the common approach checked in the FigCraft, DeckCraft,
DesignCraft, PDFCraft, GridCraft, WordCraft and VectorCraft source repositories:
one staged filesystem tree, nFPM for RPM/DEB, MIME registration, desktop entry,
and distinct application/document icons.

The approved classic document icon is in `Design/Document Icon - approved.figcraft`
and `assets/logo/document/document.svg`. The application logo is unchanged.
Windows and macOS package building and file association are deferred.
Packages include both the desktop application and the headless `drawcraft-cli` executable.
Native documents now use an uncompressed CBOR payload with a DrawCraft binary
signature; older JSON prototype drawings are intentionally unsupported. Preserve
any existing Library catalog separately before switching test builds.

## Build and verification

With Rust, nFPM, Python 3, binutils and native graphical build prerequisites,
run `bash packaging/linux/package.sh`. The default output is `target/packages`.
Use `bash packaging/linux/verify.sh path/to/package.tar.gz` to check isolated MIME
registration, the desktop handler and the separate document icon without installation.

Final manual check: install the local RPM through the user's normal authenticated
package manager, verify the icon in Files, double-click a native drawing with the
app closed and again while another unsaved drawing is open. Uninstallation should
remove the OS registration but never user drawings or the Library.

## GitHub release build matrix

The Linux-only GitHub workflow builds and verifies the same staged app and CLI
for the distribution formats used by the sibling FigCraft and GridCraft releases:

| CPU | Packages |
| --- | --- |
| x86-64 | DEB, RPM, tar.gz, AppImage + zsync, Arch pkg.tar.zst, Flatpak |
| ARM64 (aarch64) | DEB, RPM, tar.gz, AppImage + zsync, Arch pkg.tar.zst, Flatpak |
| RISC-V 64 | DEB, RPM, tar.gz |

Native x86-64 and ARM64 tests run on their own hosted Ubuntu runners. RISC-V
builds use a pinned cross-toolchain setup from the sibling Craft release
infrastructure and run headless CLI/document smoke checks under QEMU.
This does not claim native RISC-V desktop GPU/hardware testing. AppImage uses
pinned official appimagetool/runtime digests, and the Flatpak bundle is
installed and tested only on its disposable runner. Flatpak document access
is granted to Documents, Downloads and Pictures; other files use portals.
AppImage exposes the bundled CLI with `DrawCraft.AppImage cli --help` and makes
no automatic changes to the user's desktop registration.

Every package is an Actions artifact until all build and smoke checks pass.
A final job collects the complete Linux package matrix and SHA-256 checksums.
Publishing a GitHub Release, signing keys and OCI registries are separate
release operations; do not claim signed or published artifacts merely because
a build was configured. Windows/macOS and FreeBSD remain out of scope.
