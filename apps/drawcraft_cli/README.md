# DrawCraft CLI

The `drawcraft-cli` binary edits native DrawCraft documents without opening a window.
It uses the same Rust engine, uncompressed CBOR codec, text and image layout, and
PNG/SVG exporter as the desktop. Everything remains editable in DrawCraft.

## Using the CLI with an AI agent

An agent with terminal access can read this guide at
`/usr/share/doc/drawcraft/CLI.md` on installed Linux packages, then run
`drawcraft-cli --help` and `drawcraft-cli edit --help`. Ask it to create a
new drawing, inspect stable object IDs after each batch, export a preview if
needed, and open the finished native file with `drawcraft FILE.drawcraft`.
It does not need an MCP server. Work in a new file unless the user explicitly
requests edits to an existing drawing; do not overwrite or concurrently edit
an open desktop document.

## Basic commands

```sh
drawcraft-cli --help
drawcraft-cli new circuit.drawcraft
drawcraft-cli edit circuit.drawcraft shape rectangle 20 20 140 60
drawcraft-cli edit circuit.drawcraft arrow 160 50 220 50
drawcraft-cli edit circuit.drawcraft text 20 100 'Voltage $V=IR$'
drawcraft-cli inspect circuit.drawcraft
drawcraft-cli edit circuit.drawcraft style 1 --stroke '#334455' --fill '#eeeeff'
drawcraft-cli edit circuit.drawcraft move 1 20 -10
drawcraft-cli edit circuit.drawcraft resize 1 180 80
drawcraft-cli edit circuit.drawcraft group 1 2
drawcraft-cli edit circuit.drawcraft ungroup 1
drawcraft-cli edit circuit.drawcraft delete 2
drawcraft-cli export circuit.drawcraft circuit.png --all --scale 2
drawcraft-cli export circuit.drawcraft selection.svg --id 1,3 --transparent --embed-scene
```

Use `drawcraft-cli edit --help` for the full list of edit commands, including line,
circle, triangle, pen, editable text, image import, tables, cell editing and styling.
The image command uses the existing importer; table cells use zero-based row/column
indices. IDs are stable within a document. Resize applies to ungrouped area shapes,
images and pen strokes; other objects have specialized editing rules.

A newly created object prints its ID. `inspect` returns the objects in stacking order
with coordinates, style, groups, text and table cells. Errors go to stderr with a
nonzero exit code. The CLI never silently replaces an existing file for `new` or
`export`; pass `--force` when that is intended. Editing an existing file is explicit. Edits follow symbolic links to
existing regular .drawcraft drawings. New drawings and exported images refuse
symbolic-link destinations, even with --force. Exclusive creation publishes
a complete temporary file without overwriting another writer's file; it fails
safely if the destination filesystem does not support hard links.

## Batch edits

For a large series of commands, use `apply`, which opens the document once and
atomically saves it only after all edits succeed. The script contains one edit
command per line, with **literal tab-separated arguments**. Spaces within text are
preserved. Blank lines and lines beginning with `#` are skipped. No shell commands
are executed by DrawCraft.

```sh
printf 'shape\trectangle\t0\t0\t100\t60\ntext\t20\t80\tOhm law: $V=IR$\n' > edits.tsv
drawcraft-cli apply circuit.drawcraft edits.tsv
# Or pass a literal TSV script on standard input:
drawcraft-cli apply circuit.drawcraft - < edits.tsv
```

The command fails without changing the saved file if any operation is invalid.
The CLI and desktop share a writer lock for the same canonical drawing path,
including forced recreation. An active batch may hold an OS lock while waiting
for input; retry the rejected command after the first command completes.
Empty lock files persist in a hidden .drawcraft-locks directory beside drawings;
the operating system releases actual locks on exit (including after a crash).
Do not remove the lock directory while CLI commands or desktop saves are running.
Native document changes are not automatically synchronized with a simultaneously
open desktop window; stale named desktop saves refuse to overwrite a changed file.
Close/reopen or Save As to preserve edits. Version 2 native files use binary image bytes
and CRC32C; v1 files remain readable, but older builds cannot read newly saved v2 files.
A completed save remains successful if the output consumer disconnects;
inspect the drawing before retrying if the new-object acknowledgement was lost. Collaboration,
persistent undo across CLI invocations, and MCP are not part of this first CLI
version.

## Recover a complete staged drawing

After an interrupted save, a complete `.drawcraft-PID-ID.tmp` may remain beside
the original document. Recovery is explicit and validates the staged native
drawing (including its v2 integrity checksum) before writing a fresh destination:

```sh
drawcraft-cli recover .drawcraft-12345-0.tmp recovered.drawcraft
```

The staged file is retained and an existing destination is never overwritten.
Do not delete staged files until you have verified the recovered content.

## Development

```sh
cargo build --locked -p drawcraft_cli
cargo test --locked -p drawcraft_cli
target/debug/drawcraft-cli --help
```

To use the bundled Rouge Script face on a text object (ID 1):

```sh
drawcraft-cli edit drawing.drawcraft style 1 --font-family rouge-script --font-size 64
```

The bundled display faces also support `--font-family agbalumo`, `--font-family chewy`, `--font-family montez`, and `--font-family playwrite-es`.
