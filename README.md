<p align="center">
  <img src="assets/logo/png/app_icon_256.png" width="128" height="128" alt="DrawCraft logo">
</p>

<h1 align="center">DrawCraft</h1>

<p align="center">
  <b>A native Linux whiteboard for drawing, diagramming, and visual thinking.</b>
</p>

<p align="center">
  Sketch ideas, connect concepts, write equations, and build diagrams<br>
  in a clean, customizable workspace.
</p>

<p align="center">
  <img alt="Version 1.0.0" src="https://img.shields.io/badge/version-1.0.0-64748b?style=flat-square">
  <a href="LICENSE"><img alt="PolyForm Noncommercial" src="https://img.shields.io/badge/license-PolyForm%20Noncommercial-64748b?style=flat-square"></a>
</p>

<br>

<p align="center">
  <img src="assets/previews/hero.png" alt="A signal-processing diagram in the proposed DrawCraft interface" width="100%">
  <br><sub><b>Digital signal processing:</b> a sample drawing made in DrawCraft, shown in the new interface design.</sub>
</p>

<p align="center">
  <a href="#a-look-around">A look around</a> ·
  <a href="#why-drawcraft">Why DrawCraft</a> ·
  <a href="#design">Design</a> ·
  <a href="#project-status">Project status</a> ·
  <a href="#license">License</a>
</p>

## A look around

| | |
| :---: | :---: |
| ![Shape properties](assets/previews/gallery-workflow.png) | ![Editable text](assets/previews/gallery-notes.png) |
| <sub><b>Drawing tools.</b> Contextual stroke, fill, and style controls.</sub> | <sub><b>Text.</b> Typography controls and inline mathematical notation.</sub> |
| ![Table editing](assets/previews/gallery-checklist.png) | ![Reusable object library](assets/previews/gallery-circuit.png) |
| <sub><b>Tables.</b> Editable rows, columns, and cells.</sub> | <sub><b>Library.</b> Reuse saved objects and groups.</sub> |
| ![Live room](assets/previews/gallery-brainstorm.png) | ![Dark canvas](assets/previews/gallery-architecture.png) |
| <sub><b>Collaboration concept.</b> Design reference; not included in 1.0.0.</sub> | <sub><b>Dark mode.</b> A consistent workspace in both themes.</sub> |

## Why DrawCraft

- **A focused canvas.** Compact tools, contextual properties, and unobtrusive dialogs keep the drawing in view.
- **Flexible drawing.** Combine shapes, connectors, freehand strokes, text, equations, images, and tables on the same canvas.
- **Reusable work.** Store objects or groups in a persistent local Library and insert independent copies into new drawings.
- **Group and arrange.** Multi-select, group, rotate, delete, and reorder objects with undo/redo.
- **Your workspace.** Use the infinite canvas, fixed screen grid, pan and zoom, and contextual appearance controls.
- **Keep and share drawings.** Save native CBOR `.drawcraft` files, reopen drawings, and export PNG or SVG. The headless CLI shares the drawing engine.

## Design

The [FigCraft design document](Design/DrawCraft.figcraft) contains 23 interface screens, covering drawing tools, appearance, file management, Settings, collaboration, and contextual menus.

## Project status

DrawCraft 1.0.0 is the first integrated native Rust desktop baseline, built and tested on Fedora Linux. It includes the drawing tools, text and LaTeX, tables, local Library, images, grouping, native documents, connectors, PNG/SVG export, and CLI. The previews above include design references; not every design screen is implemented.

Linux packaging is documented in [packaging/README.md](packaging/README.md). For deferred behavior and known limitations, see [ISSUES.md](ISSUES.md) and [RELEASE_1.0_CHECKLIST.md](RELEASE_1.0_CHECKLIST.md). Collaboration, the full Settings panel, and voice dictation are future work.

## License

DrawCraft is source-available under the [PolyForm Noncommercial License 1.0.0](LICENSE). Commercial use is not permitted under this license.
