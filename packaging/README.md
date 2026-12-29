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

The workflow builds Linux development artifacts only. Nothing publishes a release.
