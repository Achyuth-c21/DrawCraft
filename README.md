<p align="center">
  <img src="assets/logo/png/app_icon_256.png" width="128" height="128" alt="DrawCraft icon">
</p>

<h1 align="center">DrawCraft</h1>

<p align="center">
  <b>A native whiteboard for visual thinking, engineering notes, and diagrams, built in Rust.</b>
</p>

<p align="center">
  Draw an idea, explain it with mathematics, and turn it into something you can edit and share.<br>
  One canvas for students, teachers, engineers, designers, and their AI tools.
</p>

<p align="center">
  <a href="packaging/RELEASING.md"><img alt="Development version 0.1.0" src="https://img.shields.io/badge/development-0.1.0-2563eb?style=flat-square"></a>
  <img alt="Written in Rust" src="https://img.shields.io/badge/written%20in-Rust-2563eb?style=flat-square&logo=rust&logoColor=white">
  <img alt="Linux" src="https://img.shields.io/badge/platform-Linux-475569?style=flat-square&logo=linux&logoColor=white">
  <img alt="Headless CLI" src="https://img.shields.io/badge/automation-CLI-087f83?style=flat-square">
  <a href="LICENSE"><img alt="PolyForm Noncommercial 1.0.0" src="https://img.shields.io/badge/license-PolyForm%20Noncommercial-475569?style=flat-square"></a>
  <a href="https://github.com/Achyuth-c21/DrawCraft/actions/workflows/desktop-packaging.yml"><img alt="Linux package verification" src="https://github.com/Achyuth-c21/DrawCraft/actions/workflows/desktop-packaging.yml/badge.svg"></a>
</p>

<p align="center">
  <a href="https://github.com/Achyuth-c21/DrawCraft/releases"><b>Downloads</b></a> ·
  <a href="#a-look-around">Gallery</a> ·
  <a href="#why-drawcraft">Features</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#for-ai-agents">For AI agents</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

<p align="center">
  <img src="assets/previews/examples/signal-processing.png" alt="An engineering study board showing an analog waveform, discrete samples, quantization, reconstructed signal, and editable equations" width="100%">
  <br><sub><b>Signal processing.</b> Created and exported entirely by DrawCraft using the CLI. <a href="assets/previews/examples/signal-processing.drawcraft">Open the editable drawing</a>.</sub>
</p>

## A look around

<table>
<tr>
<td width="50%" valign="top"><img src="assets/previews/examples/math-notes.png" alt="Integration by parts study notes with editable LaTeX equations and a highlighted result" width="100%"><p align="center"><sub><b>Mathematics and study notes.</b> Formulas remain editable, not flattened image objects. <a href="assets/previews/examples/math-notes.drawcraft">Example file</a>.</sub></p></td>
<td width="50%" valign="top"><img src="assets/previews/examples/project-board.png" alt="Three connected project stages and an editable milestone table" width="100%"><p align="center"><sub><b>Planning and diagrams.</b> Shapes, connectors, text, and tables coexist on one canvas. <a href="assets/previews/examples/project-board.drawcraft">Example file</a>.</sub></p></td>
</tr>
</table>

These are actual PNG exports from DrawCraft 1.0.0. Download the native examples,
open them in the desktop application, and change any of their objects.

## Why DrawCraft

- **A canvas for ideas.** Freehand pen, geometric shapes, lines, arrows, smart connectors, text,
  images, and editable tables on an infinite canvas.
- **Mathematics belongs in your notes.** Write ordinary prose and inline or display LaTeX together;
  command suggestions help you discover mathematical symbols. Edit the original source at any time.
- **Keep the drawing in focus.** Compact toolbar, contextual properties, light and dark themes,
  stroke and fill controls, color picker, pan, zoom, grid, eraser, and laser pointer.
- **Organize and reuse.** Select multiple objects, group, rotate, reorder, or delete them;
  save reusable objects and groups to the local Library. Undo and redo are built into editing.
- **Native files and exports.** Save editable, binary CBOR `.drawcraft` documents; export PNG or
  SVG without losing the source drawing.
- **Built for people and automation.** The desktop app and headless command-line interface share
  the same Rust engine. An AI agent can create or edit a drawing, not just generate a screenshot.
- **Local-first.** Drawing, document editing, and the CLI work locally without an account.
  A browser is not required. Dedicated graphics hardware is not required by design;
  the desktop still needs a compatible graphics backend and drivers.

## Downloads

Find published packages on the [GitHub Releases page](https://github.com/Achyuth-c21/DrawCraft/releases).

DrawCraft development has reset to the `0.x.y` series, starting at `0.1.0`. The
existing `v1.0.0` release is preserved as a historical build. Development
versions are not automatically published; see the [release workflow](packaging/RELEASING.md)
for the one-time package transition and publishing process.
The Linux package workflow is [visible on GitHub Actions](https://github.com/Achyuth-c21/DrawCraft/actions/workflows/desktop-packaging.yml).

The Linux development-release matrix is configured as follows. Packages become available on the Releases
page after build and verification are complete; a configured package is not yet a published download.

| Linux architecture | DEB | RPM | AppImage | Flatpak | Arch | tar.gz |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| x86-64 (Intel / AMD) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| ARM64 (aarch64) | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| RISC-V 64 | ✓ | ✓ | — | — | — | ✓ |

The x86-64 and ARM64 builds use native hosted runners. RISC-V is cross-compiled and
checked using QEMU for headless operation; that does not establish native desktop GPU compatibility.
Windows, macOS, and FreeBSD are not part of this release.

## Quick start

Choose the matching package architecture (`uname -m` reports yours). Once a release
is available, download the package for your distribution. These examples use x86-64
development-package names. Set `VERSION` to the version actually listed on the
Releases page (for example, `VERSION=0.1.0` once published, or `VERSION=1.0.0`
for the historical release). If replacing a historical 1.0.0 installation with
a 0.x package, follow the [one-time transition instructions](packaging/RELEASING.md#one-time-transition-from-the-historical-100-installation) instead.

| Distribution or format | Command |
|---|---|
| Fedora / RPM | `sudo dnf install ./drawcraft-$VERSION-linux-x86_64.rpm` |
| Debian / Ubuntu | `sudo apt install ./drawcraft-$VERSION-linux-x86_64.deb` |
| Arch Linux | `sudo pacman -U ./drawcraft-$VERSION-linux-x86_64.pkg.tar.zst` |
| Flatpak | `flatpak install --user ./drawcraft-$VERSION-linux-x86_64.flatpak` |
| AppImage | `chmod +x drawcraft-$VERSION-linux-x86_64.AppImage` then `./drawcraft-$VERSION-linux-x86_64.AppImage` |
| Portable archive | Extract the tar.gz and run the included `usr/bin/drawcraft` on a compatible system. |

Native DEB, RPM and Arch packages include the desktop launcher, native-file association,
and both executables. The AppImage and Flatpak also bundle the CLI; see
[packaging instructions](packaging/README.md) for format and runtime details.

```sh
drawcraft                            # open the desktop app
drawcraft example.drawcraft          # open an existing drawing
drawcraft --version                  # desktop version, without opening a window
drawcraft-cli --version              # CLI version
drawcraft-cli --help                 # discover commands
```

For AppImage automation, use `./drawcraft-$VERSION-linux-x86_64.AppImage cli --help`.
For Flatpak, use `flatpak run --command=drawcraft-cli com.github.achyuth_c21.drawcraft --help`.
See the release checksum manifest (`SHA256SUMS.txt`) to verify your download.

### Canvas keyboard shortcuts

| Shortcut | Action |
|---|---|
| Ctrl+A | Select all canvas objects |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy / cut / paste editable DrawCraft objects |
| Ctrl+D | Duplicate the current selection |
| Delete / Backspace | Delete the selected canvas objects |
| Ctrl+G / Ctrl+Shift+G | Group / ungroup the current selection |
| Ctrl+Z / Ctrl+Shift+Z (or Ctrl+Y) | Undo / redo |
| Ctrl+N / Ctrl+O / Ctrl+S | New / open / save |

When editing text or a table cell, standard text-editing shortcuts remain local to that editor.

## For AI agents

DrawCraft has a **headless CLI** rather than requiring an MCP server or a desktop session.
It uses the same editing engine and native document format as the GUI. Agents can
discover operations through `--help`, save a real editable drawing, inspect object IDs,
and export a preview.

```sh
drawcraft-cli new circuit.drawcraft
drawcraft-cli edit circuit.drawcraft shape rectangle 20 20 140 60
drawcraft-cli edit circuit.drawcraft arrow 160 50 220 50
drawcraft-cli edit circuit.drawcraft text 20 100 'Voltage $V=IR$'
drawcraft-cli inspect circuit.drawcraft
drawcraft-cli export circuit.drawcraft circuit.png --all --scale 2
drawcraft circuit.drawcraft
```

For bigger drawings, `drawcraft-cli apply` processes tab-separated commands, opening and
saving the document once. An invalid operation leaves the saved document unchanged.
The CLI can create shapes, pens, text, equations, images and tables; edit styles and table
cells; group, move, resize or delete objects; and export all or selected objects.

- [Full CLI guide](apps/drawcraft_cli/README.md) (also installed at `/usr/share/doc/drawcraft/CLI.md` with native packages).
- `drawcraft-cli edit --help` for the available operations and arguments.
- Work on a new drawing or a copy; do not edit a document simultaneously in the desktop and CLI.

Try this prompt with any AI coding agent that has terminal access:

> Read the installed DrawCraft CLI guide. Create an editable signal-processing study
> board showing sampling and quantization with labeled diagrams and LaTeX equations.
> Save it as a new .drawcraft file, export a PNG preview, and inspect the result.

The three example images above were produced through that same CLI, using the actual
DrawCraft renderer. No external image generator was involved.

## Architecture

DrawCraft is a Cargo workspace built around a reusable engine. The GUI is native
`eframe` / `egui`; the CLI uses `clap`. Both use the same scene, engine, text and math
layout, document storage, and exporter.

```mermaid
flowchart TD
    U[Desktop user] --> A[drawcraft_app]
    AI[AI agent or script] --> C[drawcraft_cli]
    A --> E[drawcraft_engine]
    C --> E
    E --> S[drawcraft_scene]
    S --> R[drawcraft_render]
    R --> M[drawcraft_math]
    E --> ST[drawcraft_storage]
    ST --> F[Native .drawcraft files]
    S --> EX[drawcraft_export]
    R --> EX
    A --> R
```

| Crate | Responsibility |
|---|---|
| `drawcraft_app` | Desktop window, canvas input, tools, panels, and native dialogs |
| `drawcraft_cli` | Headless creation, editing, inspection, batch commands and export |
| `drawcraft_engine` | Shared editing operations, selection, transforms, grouping, history |
| `drawcraft_scene` | Object data, styles, geometry, stable IDs and drawing order |
| `drawcraft_render` | CPU canvas rendering with tiny-skia; shaped text via Parley |
| `drawcraft_math` | LaTeX parsing, layout and mathematical rendering with RaTeX |
| `drawcraft_storage` | Versioned CBOR documents and persistent Library |
| `drawcraft_export` | PNG and SVG export |
| `drawcraft_room` | Reserved for future collaboration work |

Read [ARCHITECTURE.md](ARCHITECTURE.md) for the detailed design and
[AGENTS.md](AGENTS.md) for development conventions.

## Build from source

Install a current stable Rust toolchain and native Linux build dependencies
(for example on Debian/Ubuntu: pkg-config, libwayland-dev, libxkbcommon-dev,
libfontconfig1-dev, libdbus-1-dev, and libx11-dev).

```sh
git clone https://github.com/Achyuth-c21/DrawCraft.git
cd DrawCraft
cargo run --locked --release -j2 -p drawcraft_app
cargo build --locked --release -j2 -p drawcraft_cli
target/release/drawcraft-cli --help
cargo fmt --all -- --check
cargo test --locked -j2 -p drawcraft_app -p drawcraft_engine -p drawcraft_storage -p drawcraft_cli -p drawcraft_export -p drawcraft_scene -p drawcraft_render -p drawcraft_math
cargo clippy --locked -j2 -p drawcraft_app -p drawcraft_engine -p drawcraft_storage -p drawcraft_cli -p drawcraft_export -p drawcraft_scene -p drawcraft_render -p drawcraft_math --all-targets -- -D warnings
```

The Linux package builders, verification process, and distribution matrix are documented in
[packaging/README.md](packaging/README.md).

## Documents and privacy

Drawings are stored locally in DrawCraft's native versioned CBOR format. CBOR is a
binary serialization format, **not encryption**. Version 2 stores images as native byte
strings and includes a CRC32C integrity checksum. Existing version-1 CBOR drawings and
libraries remain readable; older DrawCraft builds cannot open newly saved version-2 files.
Older JSON prototype files and Excalidraw files are not compatible. The Library stores
reusable editable scene fragments locally. Keep backups of important documents.
Desktop and CLI share writer locks; a stale desktop save refuses to overwrite external
changes. This is not live synchronization, and undo history remains session-based.

## Roadmap

DrawCraft development continues in the 0.x series, starting at 0.1.0. The
historical 1.0.0 integrated Linux release remains available. The desktop and CLI
have passed local Fedora verification; broader distribution checks run on GitHub Actions.
The focus is a reliable drawing and notes workflow, not every feature in the proposed designs.

- Local English voice dictation and AI-assisted note organization.
- Filled freeform curved paths.
- Expanded settings, accessibility, and collaboration improvements.

These items are planned or deferred, not shipped features. Library drag-and-drop,
search autofocus and non-overlapping click insertion are already implemented. Read
[ISSUES.md](ISSUES.md), [FEATURES.md](FEATURES.md), and the [review ledger](CODE_REVIEW.md).
The [original interface design](Design/DrawCraft.figcraft) is also available; it includes
concepts beyond the current version.

Feedback and helpful bug reports are welcome via [GitHub Issues](https://github.com/Achyuth-c21/DrawCraft/issues).
Include your version, Linux distribution, steps to reproduce the issue, and a minimal
example drawing if possible.

## License and inspiration

DrawCraft is source-available under the [PolyForm Noncommercial License 1.0.0](LICENSE).
Commercial use is not permitted under this license.

The project is independent and takes inspiration from the native Rust, modular,
agent-friendly approach of [FigCraft](https://github.com/storytold/figcraft) and
[GridCraft](https://github.com/storytold/gridcraft). DrawCraft's own implementation,
logo, documents and examples are developed for this project. Third-party dependencies
and bundled fonts retain their respective licenses.

<p align="center">
  <sub>Made for anyone who thinks better with a pen, a diagram, or an equation.</sub>
</p>
