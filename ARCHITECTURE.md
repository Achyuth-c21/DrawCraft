# DrawCraft architecture

**Status:** Native desktop drawing and headless CLI implementation; collaboration and remaining settings are planned.

DrawCraft will be a native desktop application written in Rust, with a Cargo workspace organized around a reusable drawing engine. The interface design is available in [DrawCraft.figcraft](Design/DrawCraft.figcraft). The architecture is inspired by the modular, command-driven approach of the [Craft applications](https://github.com/storytold/gridcraft), without copying their implementation.

## Design decisions

- Native desktop Rust application, with no browser-based UI required.
- Maintain a small set of independent crates, all named with the `drawcraft_` prefix and underscores.
- Keep scene data, editing logic, rendering, storage, and export separate from the desktop UI.
- Desktop interactions and CLI operations must use the same engine commands.
- Prefer CPU rendering of canvas content; use the available GPU for presenting the interface through eframe. A dedicated GPU is not required.
- Keep external dependencies behind their corresponding crate boundaries so a dependency can be replaced without rewriting the engine.

## Workspace structure

| Crate | Responsibility | External dependencies |
| --- | --- | --- |
| `drawcraft_app` | Native desktop window, toolbar, panels, dialogs, input, shortcuts, and display of the canvas. | **eframe, egui, wgpu** |
| `drawcraft_scene` | Drawing data: object IDs, shapes, lines/arrows, text, images, tables, style, positions, transforms, and stacking order. | **kurbo** for 2D geometry and path calculations |
| `drawcraft_engine` | Shared editing commands; pointer gestures; canvas coordinate conversion; selection, resizing, movement, grouping, and undo/redo. | Our own Rust code, using the scene |
| `drawcraft_render` | Render visible objects into canvas pixels, with regular text shaping, alignment, wrapping and inline layout. | **tiny-skia, Parley**; math layout via `drawcraft_math` |
| `drawcraft_math` | LaTeX parsing, mathematical layout, baseline metrics, and equation placement for canvas rendering and export. | **RaTeX** (`ratex-parser`, `ratex-layout` and supporting crates as required) |
| `drawcraft_storage` | Native `.drawcraft` save/open, regular and collaboration autosave, preferences, recent drawings, and persistent Library. | `serde`, `ciborium` |
| `drawcraft_export` | PNG and SVG export from the shared scene; transparent/background, light/dark, scale, and optional native scene metadata. PDF deferred. | **png**, existing shared vector and raster renderer |
| `drawcraft_cli` | Headless drawing creation, editing, inspection, command execution, and export, usable by people and AI agents. | **clap** |
| `drawcraft_room` | Host/join rooms, synchronize scene edits and named cursors, and handle disconnect/reconnect. | Networking approach deferred; Tokio/WebSocket transport is a candidate |

Bold dependencies are confirmed choices. Proposed dependencies are candidates, not final commitments.

## Runtime flow

The editable architecture drawing is available in [Application-flow.drawcraft](Design/Application-flow.drawcraft).

Arrows below represent runtime requests and data flow, not Cargo crate dependencies. Returning data does not create a circular crate dependency.

```mermaid
flowchart TD
    User[User sees canvas and clicks or drags] --> App[drawcraft_app: eframe + egui]
    AI[User / AI / automation] --> CLI[drawcraft_cli: clap]
    App --> Engine[drawcraft_engine: shared commands]
    CLI --> Engine
    Engine --> Scene[drawcraft_scene: kurbo]
    Scene --> Render[drawcraft_render: tiny-skia + Parley]
    Engine -->|LaTeX source and text style| Math[drawcraft_math: RaTeX]
    Math -->|Equation metrics and validation| Engine
    Math -->|Positioned glyphs and paths| Render
    App -->|UI elements| GPU[wgpu: display composition]
    Render -->|Canvas pixels| GPU
    GPU --> Screen[Updated canvas on screen]
    Screen --> User
    Engine -->|Save or load request| Storage[drawcraft_storage]
    Storage -->|Loaded drawing or Library data| Engine
    Storage <--> Native[Native drawing and Library files]
    Engine -->|Export request| Export[drawcraft_export]
    Scene -->|Vector objects| Export
    Render -->|Raster image| Export
    Math -->|Math geometry| Export
    Export --> Files[PNG, SVG, JPEG, WebP or PDF]
    Room[drawcraft_room] <--> Engine
```

For example, when a user selects Rectangle and drags, eframe receives the operating-system input, egui forwards the gesture, and the engine translates screen positions into canvas coordinates. The engine creates an object in the scene. Tiny-skia rasterizes the visible canvas; eframe uses wgpu to display it alongside the interface. The CLI can make the same change without opening a window. Loading returns scene data to the engine; saving persists it. Export uses scene geometry for vector formats or the CPU renderer for raster formats, and does not need wgpu or an open window. The room exchanges scene commands and presence data with the engine.

## Text and mathematics

Parley provides ordinary text shaping, wrapping, alignment, and inline boxes. RaTeX parses LaTeX and calculates mathematical layout. The two must work together so equations match the surrounding text's size and baseline, large operators remain correctly sized, and line height adapts to tall symbols. Standalone text starts with a natural width; a horizontal resize sets a fixed paragraph width and reflows its contents at the original font size. Height follows measured content, and the selected width persists through editing, undo/redo and native files. Shapes expand as their text grows. Standalone text editing offers math-command suggestions with rendered symbol previews. The shared math crate owns the searchable, parser-tested command templates; the desktop text widget owns completion focus and insertion, and caches theme-aware previews from the same RaTeX renderer. Suggestions operate only inside math delimiters, leave ordinary prose unchanged, and insert editable LaTeX source rather than saved image objects. The popup follows the first FigCraft suggestion design using shared DrawCraft panel colors, stable width, bounded rows and viewport-aware placement. Table-cell integration remains separate work.

When either the desktop app or CLI submits an equation, the shared engine passes the LaTeX source and style to the math crate. The equation layout returns width, height and baseline metrics so the engine can size shapes and preserve line spacing. The renderer and exporter consume the positioned glyphs and paths; the engine does not rasterize pixels.

The exact glyph rendering bridge, font selection, and behavior of advanced expressions should be verified with targeted tests.

## Files, exports and Library

- The native drawing format is `.drawcraft`: current version 2 uses an eight-byte DrawCraft signature (`DRAWCB2\0`), a versioned CBOR envelope containing the ordered scene, stable IDs, geometry, table state and lossless premultiplied image byte strings, then a four-byte big-endian CRC32C of the CBOR payload. The version-1 reader accepts the previous `DRAWCBR\0` signature and hexadecimal images. Prior builds cannot read newly saved v2 files. Checksum validation detects accidental corruption, not malicious tampering or encryption. Storage streams files without an arbitrary total size cap or whole-document buffer, flushes and synchronizes a sibling temporary file before atomic publication, and synchronizes the parent directory on Unix; failure after publication warns that durability is uncertain. Undo history and presentation tools remain session-only. Old JSON prototypes and Excalidraw files are intentionally unsupported. Library catalogs share the versioned framing with their own type marker. Desktop and CLI writers share stable locks; stale named saves are refused rather than overwriting external edits. Recovery of complete staged drawings is explicit and never deletes source data.
- Regular-canvas and collaboration-canvas autosave are separate preferences.
- Use a single persistent Library file `~/.drawcraft/library.drawcraft` (versioned catalog of named editable scene fragments); load it automatically, save updates atomically on add/delete, and insert independent copies with fresh scene-local IDs and remapped group membership. Failed catalog loads preserve the existing file. The native Library panel follows the Toolbar design.
- PNG and SVG export use the approved Export Image dialog and the shared renderer; SVG uses the same vector geometry, glyph outlines, and RaTeX SVG equations, with raster images embedded. Exports fit only the selected objects (including groups), exclude editor chrome, support 1x/2x/3x, and optionally embed the selected native scene. The Export button is disabled without a selection; successful file writes close the dialog, while cancellation or failure preserves its options. JPEG, WebP and PDF are deferred.
- Keep file-format and export implementations behind dedicated crates rather than mixing them into the UI.

## Headless CLI

The `drawcraft-cli` executable operates on explicit native files through the same engine and storage APIs as the desktop. Object-ID commands avoid ambiguous pointer hit tests, and tab-delimited batch operations validate all edits before a single atomic save. Select an explicit ID set or `--all` for export. See [CLI commands](apps/drawcraft_cli/README.md).

## Collaboration

The preferred design is host-owned rooms: the host's laptop acts as the session hub, with no central DrawCraft server. Participants see live color-coded cursors and named join/leave notifications. Ending the room disconnects all participants; temporary network drops may allow reconnection. Remote reachability, authentication, security, synchronization protocol, and transport dependencies must be decided later. Direct LAN hosting is the initial candidate, not a final networking limitation.

## Canvas navigation

Document geometry is always in world coordinates. The desktop camera maps world points to viewport positions through a world origin and zoom factor; all pointer gestures, text and table editors, hit tests, live overlays and grid lines use the inverse or forward transform. Native files retain document geometry, not camera state. A bounded overscanned raster region is shifted during panning and used during editing and panning. During zoom, paths and shape outlines are rendered directly as vector geometry in scene order; images and bounded text/table content use local textures, and the idle renderer restores its exact-density viewport only when text or table content needs it. Vector/image-only navigation stays at final quality without an idle-frame raster rebuild. The Hand tool, middle-button or Space+drag pan; regular scrolling pans, Ctrl+scroll/pinch zoom about the pointer, and the existing zoom controls and Ctrl+plus/minus zoom the viewport center. The Linux Wayland adapter listens to the compositor pointer-gestures protocol through the existing window connection (not raw input devices). The approved grid repeats dashed 20-point subdivisions and solid 100-point major lines on the GPU.

## Editing history

The shared engine retains up to 100 completed scene edits. A pointer gesture, eraser sweep, or finished cell-editing session creates one history entry. Immutable image pixels and pen samples are reference-counted across snapshots. Undo and redo restore geometry, content, stacking order and IDs; cursor tools, selection, canceled gestures and viewport settings are not document history. The desktop uses the existing history controls and Ctrl/Command+Z, Ctrl/Command+Shift+Z or Ctrl/Command+Y; native text widgets retain their own text-editing shortcuts.

## Prototype sequence

1. Create the Rust workspace and crate boundaries.
2. Open a native eframe/egui window with the approved toolbar and blank canvas.
3. Build the scene, geometry, and command engine; draw a rectangle.
4. Implement rendering, editing/selection, pan, zoom, grouping and undo/redo.
5. Add native save/open and CLI commands using the same engine.
6. Implement the remaining drawing tools, text and math, and exports.
7. Add the room feature after the local drawing workflow works end to end.

Each stage should be tested before building the next. No framework selection implies that performance has been benchmarked; measure the representative canvas on the target hardware.

## References

- [eframe](https://docs.rs/eframe/) and [egui](https://docs.rs/egui/)
- [wgpu](https://wgpu.rs/)
- [kurbo](https://docs.rs/kurbo/)
- [tiny-skia](https://docs.rs/tiny-skia/)
- [Parley](https://docs.rs/parley/)
- [RaTeX](https://github.com/erweixin/RaTeX)
- [clap](https://docs.rs/clap/)
- [Serde](https://serde.rs/) and [Ciborium](https://docs.rs/ciborium/) (Apache-2.0; CBOR, RFC 8949)
- [image](https://docs.rs/image/), [svg](https://docs.rs/svg/), and [krilla](https://docs.rs/krilla/)
- [FigCraft architecture](https://github.com/storytold/figcraft/blob/main/docs/architecture.md)
- [GridCraft architecture](https://github.com/storytold/gridcraft/blob/main/docs/architecture.md)

## Table placement milestone (branch 08)

Tables are scene objects with a row-major grid of UTF-8 cells. The scene supplies cell geometry and hit testing, the shared engine inserts and edits cells, and the renderer draws the grid and clips overflow. The desktop uses a native multiline cell editor: Enter inserts a newline, Ctrl+Enter or an outside click finishes, Escape restores the prior cell content. Cell metrics are cached; the affected column measures natural widths and recomputes wrapped height only at changed widths. Each track stores its manual baseline separately from its derived size. Grid-line drags constrain a column or set the minimum row height; outer sides resize only the edge track. Further horizontal typing can expand a manually constrained column again while keeping its manual width as a baseline. Row heights always follow the tallest cell. Shared scene bounds anchor the table while it grows or shrinks.

## Object eraser milestone (branch 09)

The eraser uses the shared scene hit test to remove whole objects, including their associated content. A press marks the topmost object and fades it; a drag samples between pointer events to mark further objects. Release deletes the marked objects together, while Escape cancels and restores their normal opacity. The cursor ring is a desktop-only overlay. No partial stroke cutting or global undo is introduced here.

## Presentation laser milestone (branch 10)

The laser is a desktop-only presentation overlay. It shows a red glowing pointer and draws a short, fading trail during a held mouse gesture; samples expire independently after 0.85 seconds. It never creates or changes a scene object, invalidates the permanent raster cache, or enters document history.

## Object properties (branch 15)

Object appearance is sparse, keyed by stable scene ID and serialized with defaults for older native v1 drawings. The shared engine records complete appearance changes, text formatting/reflow and table count changes in undo history; removal cleans up associated styles. Both CPU rendering and interactive GPU previews resolve theme ink, opacity, width, stroke patterns and fill consistently. Shape rounding, deterministic sketch roughness and clipped hatch segments are generated from shared world geometry. The approved properties panel floats beside the selected object, stays within the viewport, and is conditional on selected object type and excludes its controls from canvas gestures. Text formatting uses actual Parley font family, size, line spacing and alignment; table track count changes append or remove trailing rows and columns and keep retained cells.

### Linux packaging
The Linux packaging entry points under `packaging/linux` follow the Craft repository
pattern: stage one native desktop filesystem tree, use nFPM for DEB/RPM, register
only `.drawcraft` with a dedicated MIME type and document icon, and refresh desktop
caches during normal authenticated installation and removal. The desktop request
queue forwards file-manager paths to the same validated storage routine as File > Open.
A named or edited drawing is protected by opening another window, while ordinary
startup remains empty. Windows and macOS packaging is deferred.
See [packaging/README.md](packaging/README.md).

## Smart connectors

Arrows can snap either endpoint anywhere along the actual outline of a rectangle, triangle or ellipse, including corners. The scene stores the target's stable ID, local edge or quarter-curve index, and continuous position fraction as optional CBOR fields; older documents without bindings still load. The engine uses a twelve-logical-point snap radius at any zoom for both drawing previews and endpoint drags. Moving, resizing or rotating a target recomputes only attached endpoints, preserving free endpoints and bends. A target deletion freezes its endpoint where it last appeared; undo restores the binding. Group movement and Library fragments remap or translate attachments without linking back to other documents. The CLI shares these drawing and movement rules, and Inspect reports bindings when present. No separate routing engine or dependency is required.

The desktop uses magnetic endpoint movement as the only snap feedback. The ordinary arrow preview jumps onto the target edge within the fixed screen-space tolerance; there are no endpoint dots, highlight overlays or extra scene objects. Leaving the tolerance releases the preview, and committing preserves the attachment.
## Inline checkbox command
DrawCraft recognizes exact standalone math spans `$\cb{0}$` and `$\cb{1}$` as unchecked and checked inline boxes. The filled rounded checkbox uses text ink for its border/fill and a contrasting tick. Both states share dimensions and the paragraph's existing baseline and wrapping. Autocomplete offers both state templates using the existing math-context suggestion list. Change the digit using the normal text editor; the source stores the state directly. There is no click handler, extra scene field, or change to RaTeX.
