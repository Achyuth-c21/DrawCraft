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

The workflow builds and verifies native Linux x86-64 and ARM64 RPM, DEB and
tar.gz artifacts on master. It does not publish a release automatically.

## Distribution roadmap

The FigCraft and GridCraft Linux release assets provide the reference matrix:
x86-64/ARM64 AppImage (and zsync), DEB, RPM, Flatpak, Arch pkg.tar.zst, and
tar.gz; RISC-V 64-bit DEB/RPM/tar.gz. DrawCraft currently verifies native
DEB/RPM/tar.gz for x86-64 and ARM64 through CI. AppImage, Flatpak, Arch
packaging and RISC-V cross-build/runtime testing still need their own
verified builders; signed/OCI artifacts require separate signing and registry
setup. Do not advertise these formats or architectures until the artifacts
are built and tested. Windows/macOS and FreeBSD are outside the current
Linux-only release scope.
