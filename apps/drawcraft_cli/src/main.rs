//! The headless DrawCraft frontend uses the same scene, engine, codec and exporter as the desktop.
use clap::{Args, Parser, Subcommand, ValueEnum};
use drawcraft_engine::Engine;
use drawcraft_export::{Format, Options};
use drawcraft_scene::{
    Point, Rect, Scene, ShapeKind,
    style::{LineStyle, TextFamily},
};
use std::{
    fs,
    // Fallible Write operations replace panic-prone printing to a disconnected pipe.
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

// Canonical paths and OS locks keep filesystem coordination separate from drawing operations.
mod files;

/// Commands operate on explicit native files, with no GUI, global session or hidden document state.
#[derive(Parser)]
#[command(
    name = "drawcraft-cli",
    version,
    about = "Create, edit, inspect and export DrawCraft drawings"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
// Separate file lifecycle, inspection, and editing so read-only commands never save.
#[derive(Subcommand)]
enum Command {
    /// Create an empty native document. Existing files are protected unless --force is supplied.
    New {
        file: PathBuf,
        #[arg(long)]
        force: bool,
    },
    /// Show objects, stable IDs, bounds, text, groups and appearance.
    #[command(alias = "list")]
    Inspect { file: PathBuf },
    /// Apply one editable operation and save the document.
    Edit {
        file: PathBuf,
        #[command(subcommand)]
        operation: Edit,
    },
    /// Apply tab-separated command arguments from a script, saving once only if all edits succeed.
    Apply { file: PathBuf, script: PathBuf },
    /// Export specified objects or explicitly request the whole drawing.
    Export {
        file: PathBuf,
        output: PathBuf,
        // Require explicit export selection to avoid accidentally exporting the whole canvas.
        #[arg(long, conflicts_with = "id", required_unless_present = "id")]
        all: bool,
        #[arg(long, value_delimiter = ',', required_unless_present = "all")]
        id: Vec<u64>,
        #[arg(long)]
        transparent: bool,
        #[arg(long)]
        dark: bool,
        #[arg(long, default_value_t = 1)]
        scale: u32,
        #[arg(long)]
        embed_scene: bool,
        #[arg(long)]
        force: bool,
    },
}

/// A single operation grammar is used for both interactive CLI invocation and batch files.
#[derive(Parser)]
#[command(name = "edit")]
struct EditLine {
    #[command(subcommand)]
    operation: Edit,
}

// Keep CLI shape names mapped to the shared scene model.
#[derive(Clone, Copy, ValueEnum)]
enum Area {
    Rectangle,
    Triangle,
    Circle,
}
// Restrict style names to values supported by the shared renderer.
#[derive(Clone, Copy, ValueEnum)]
enum Stroke {
    Solid,
    Dashed,
    Dotted,
}
/// Font choices mirror the document's existing text families.
#[derive(Clone, Copy, ValueEnum)]
enum FontChoice {
    Inter,
    Serif,
    Monospace,
    RougeScript,
    Agbalumo,
    Chewy,
    Montez,
    PlaywriteEs,
}

// Reuse one grammar for individual and batch commands; all edits are explicit.
#[derive(Subcommand)]
enum Edit {
    /// Draw a rectangle, triangle or ellipse at x/y with positive dimensions.
    Shape {
        kind: Area,
        #[command(flatten)]
        rect: Bounds,
    },
    /// Draw a directed line or arrow with the given endpoints.
    Line {
        #[command(flatten)]
        points: Endpoints,
    },
    Arrow {
        #[command(flatten)]
        points: Endpoints,
    },
    /// Draw a freehand path from successive x,y points.
    Pen {
        #[arg(required = true, allow_hyphen_values = true)]
        points: Vec<String>,
    },
    /// Add editable text, including inline/display LaTeX.
    Text {
        #[arg(allow_negative_numbers = true)]
        x: f64,
        #[arg(allow_negative_numbers = true)]
        y: f64,
        text: String,
    },
    /// Import an image at its natural dimensions.
    Image {
        path: PathBuf,
        #[arg(allow_negative_numbers = true)]
        x: f64,
        #[arg(allow_negative_numbers = true)]
        y: f64,
    },
    /// Create a table using the existing scene table layout.
    Table {
        rows: usize,
        columns: usize,
        #[command(flatten)]
        rect: Bounds,
    },
    /// Edit an existing table cell (row and column start at zero).
    Cell {
        id: u64,
        row: usize,
        column: usize,
        text: String,
    },
    /// Move an object or its complete group by dx,dy.
    Move {
        id: u64,
        #[arg(allow_negative_numbers = true)]
        dx: f64,
        #[arg(allow_negative_numbers = true)]
        dy: f64,
    },
    /// Resize an ungrouped area object; text/table/paths retain their specialized editing rules.
    Resize {
        id: u64,
        width: f64,
        height: f64,
    },
    /// Set an object's appearance; unspecified properties are preserved.
    Style {
        id: u64,
        #[arg(long)]
        stroke: Option<String>,
        #[arg(long)]
        fill: Option<String>,
        #[arg(long)]
        width: Option<f32>,
        #[arg(long)]
        opacity: Option<u8>,
        #[arg(long)]
        line: Option<Stroke>,
        #[arg(long)]
        font_size: Option<f32>,
        /// Select a saved text family using the same renderer as the desktop.
        #[arg(long)]
        font_family: Option<FontChoice>,
    },
    Delete {
        id: u64,
    },
    Group {
        #[arg(required=true, num_args=2..)]
        ids: Vec<u64>,
    },
    Ungroup {
        id: u64,
    },
}

// Shared coordinate arguments use world-space positions, not window pixels.
#[derive(Args)]
struct Bounds {
    #[arg(allow_negative_numbers = true)]
    x: f64,
    #[arg(allow_negative_numbers = true)]
    y: f64,
    width: f64,
    height: f64,
}
impl Bounds {
    fn rect(&self) -> Result<Rect, String> {
        // Reject nonfinite and degenerate extents before they reach scene geometry.
        let r = Rect::from_origin_size(Point::new(self.x, self.y), (self.width, self.height));
        if !r.is_finite()
            || !r.center().is_finite()
            || !r.width().is_finite()
            || !r.height().is_finite()
            || r.width() <= 0.
            || r.height() <= 0.
        {
            return Err("Invalid object dimensions".into());
        }
        Ok(r)
    }
}
// Directed geometry retains endpoint ordering instead of discarding direction.
#[derive(Args)]
struct Endpoints {
    #[arg(allow_negative_numbers = true)]
    x1: f64,
    #[arg(allow_negative_numbers = true)]
    y1: f64,
    #[arg(allow_negative_numbers = true)]
    x2: f64,
    #[arg(allow_negative_numbers = true)]
    y2: f64,
}
/// Parse explicit RGB/RGBA colors; "none" removes the custom color.
fn color(input: &str) -> Result<Option<[u8; 4]>, String> {
    if input.eq_ignore_ascii_case("none") || input.eq_ignore_ascii_case("default") {
        return Ok(None);
    }
    // Parse literal colors without a conversion dependency; alpha defaults to opaque.
    let h = input.strip_prefix('#').unwrap_or(input);
    if !matches!(h.len(), 6 | 8) || !h.is_ascii() {
        return Err("Use #RRGGBB, #RRGGBBAA or none".into());
    }
    let mut rgba = [0, 0, 0, 255];
    for (i, out) in rgba.iter_mut().enumerate().take(h.len() / 2) {
        *out = u8::from_str_radix(&h[2 * i..2 * i + 2], 16)
            .map_err(|_| "Invalid hexadecimal color")?;
    }
    Ok(Some(rgba))
}
/// Parse one literal freehand sample from the command line.
fn point(input: &str) -> Result<Point, String> {
    let (x, y) = input.split_once(',').ok_or("Use x,y points")?;
    let p = Point::new(
        x.parse().map_err(|_| "Invalid x coordinate")?,
        y.parse().map_err(|_| "Invalid y coordinate")?,
    );
    // Reject NaN and infinity before normalizing the pen stroke.
    if !p.is_finite() {
        return Err("Invalid point".into());
    }
    Ok(p)
}
/// Use the same shape gesture and completion rules as the desktop.
fn draw(engine: &mut Engine, kind: ShapeKind, start: Point, end: Point) -> Result<u64, String> {
    if !start.is_finite() || !end.is_finite() {
        return Err("Invalid drawing coordinates".into());
    }
    // Replay the normal desktop gesture rather than duplicating shape construction.
    engine.begin_shape(kind, start);
    engine.update_shape(end);
    engine
        .finish_shape()
        .map(|s| s.id)
        .ok_or("Invalid shape geometry".into())
}
/// Convert an unsuccessful shared-engine operation into an explicit CLI error.
fn require(changed: bool, error: &str) -> Result<(), String> {
    if changed { Ok(()) } else { Err(error.into()) }
}

/// Return a stable new-object ID when the command creates something.
fn apply(engine: &mut Engine, op: Edit) -> Result<Option<u64>, String> {
    // The CLI translates arguments; the engine remains responsible for the editable scene.
    let result = match op {
        Edit::Shape { kind, rect } => {
            let b = rect.rect()?;
            let kind = match kind {
                Area::Rectangle => ShapeKind::Rectangle,
                Area::Triangle => ShapeKind::Triangle,
                Area::Circle => ShapeKind::Circle,
            };
            // Use the approved bounds to drive the existing shape creation gesture.
            Some(draw(engine, kind, b.origin(), Point::new(b.x1, b.y1))?)
        }
        // Lines and arrows remain directed; the engine computes rotation and bounds.
        Edit::Line { points } => Some(draw(
            engine,
            ShapeKind::Line,
            Point::new(points.x1, points.y1),
            Point::new(points.x2, points.y2),
        )?),
        Edit::Arrow { points } => Some(draw(
            engine,
            ShapeKind::Arrow,
            Point::new(points.x1, points.y1),
            Point::new(points.x2, points.y2),
        )?),
        // Validate all samples before starting a gesture, then use the normal pen pipeline.
        Edit::Pen { points } => {
            let points = points
                .iter()
                .map(|v| point(v))
                .collect::<Result<Vec<_>, _>>()?;
            let (start, rest) = points.split_first().ok_or("Supply at least one point")?;
            engine.begin_shape(ShapeKind::Pen, *start);
            for p in rest {
                engine.update_shape(*p);
            }
            Some(engine.finish_shape().ok_or("Invalid pen path")?.id)
        }
        Edit::Text { x, y, text } => {
            // The desktop and CLI measure the same editable LaTeX/text layout.
            let (w, h) = drawcraft_render::measure_styled_text(&text, None, Default::default());
            Some(
                engine
                    .add_text(
                        text,
                        Rect::from_origin_size(Point::new(x, y), (w.max(2.), h.max(2.))),
                    )
                    .ok_or("Invalid text")?
                    .id,
            )
        }
        // Reuse the shared image decoder and its natural dimensions to preserve editable assets.
        Edit::Image { path, x, y } => {
            let image = drawcraft_render::load_image(&path)?;
            Some(
                engine
                    .add_image(
                        image.asset,
                        Rect::from_origin_size(
                            Point::new(x, y),
                            (image.logical_width, image.logical_height),
                        ),
                    )
                    .ok_or("Invalid image geometry")?
                    .id,
            )
        }
        // The table constructor enforces shared dimensions and track-layout rules.
        Edit::Table {
            rows,
            columns,
            rect,
        } => Some(
            engine
                .add_table(rows, columns, rect.rect()?)
                .ok_or("Invalid table dimensions")?
                .id,
        ),
        // Apply cell changes through the table engine so row and column reflow remain consistent.
        Edit::Cell {
            id,
            row,
            column,
            text,
        } => {
            require(
                engine.edit_table_cell(id, row, column, text, drawcraft_render::measure_text),
                "Invalid table cell or unchanged text",
            )?;
            None
        }
        // ID-based engine commands avoid pointer hit testing or accidentally selecting a neighbor.
        Edit::Move { id, dx, dy } => {
            engine.move_object(id, dx, dy)?;
            None
        }
        Edit::Resize { id, width, height } => {
            engine.resize_object(id, width, height)?;
            None
        }
        Edit::Delete { id } => {
            require(engine.delete_object(id), "Unknown object ID")?;
            None
        }
        Edit::Group { ids } => {
            require(
                engine.group_objects(&ids),
                "Choose distinct existing objects and complete groups",
            )?;
            None
        }
        Edit::Ungroup { id } => {
            require(engine.ungroup_object(id), "Object is not grouped")?;
            None
        }
        Edit::Style {
            id,
            stroke,
            fill,
            width,
            opacity,
            line,
            font_size,
            font_family,
        } => {
            let kind = engine
                .scene()
                .shapes()
                .iter()
                .find(|s| s.id == id)
                .ok_or("Unknown object ID")?
                .kind;
            // Start with the saved style so unspecified options never reset existing properties.
            let previous = engine.scene().style(id);
            let mut style = previous;
            if let Some(s) = stroke {
                style.stroke = color(&s)?;
            }
            if let Some(s) = fill {
                style.fill = color(&s)?;
            }
            if let Some(w) = width {
                style.width = w;
            }
            if let Some(o) = opacity {
                style.opacity = o;
            }
            if let Some(l) = line {
                style.line = match l {
                    Stroke::Solid => LineStyle::Solid,
                    Stroke::Dashed => LineStyle::Dashed,
                    Stroke::Dotted => LineStyle::Dotted,
                };
            }
            // Text size changes require remeasurement; other shape kinds have no standalone text layout.
            if let Some(size) = font_size {
                if kind != ShapeKind::Text {
                    return Err("Font size applies to text objects".into());
                }
                style.text.size = size;
            }
            if let Some(family) = font_family {
                if kind != ShapeKind::Text {
                    return Err("Font family applies to text objects".into());
                }
                // Keep CLI edits on the shared text remeasurement path below.
                style.text.family = match family {
                    FontChoice::Inter => TextFamily::Inter,
                    FontChoice::Serif => TextFamily::Serif,
                    FontChoice::Monospace => TextFamily::Monospace,
                    FontChoice::RougeScript => TextFamily::RougeScript,
                    FontChoice::Agbalumo => TextFamily::Agbalumo,
                    FontChoice::Chewy => TextFamily::Chewy,
                    FontChoice::Montez => TextFamily::Montez,
                    FontChoice::PlaywriteEs => TextFamily::PlaywriteEs,
                };
            }
            // Validate the complete style before touching the scene; unchanged styles need no engine edit.
            require(style.valid(), "Invalid object style")?;
            if style != previous {
                // A font change reflows text bounds; ordinary appearance changes need no reflow.
                let changed = if style.text != previous.text {
                    engine.set_text_format(id, style, drawcraft_render::measure_styled_text)
                } else {
                    engine.set_object_style(id, style)
                };
                require(changed, "Could not apply style")?;
            }
            None
        }
    };
    Ok(result)
}
/// Load and validate exactly once for an entire edit sequence.
fn open_engine(path: &Path) -> Result<Engine, String> {
    // Each command starts from the validated saved scene, not a hidden GUI session.
    let mut engine = Engine::default();
    engine.open_scene(drawcraft_storage::load(path)?)?;
    Ok(engine)
}
/// Read-only output uses fallible writes so piping inspect into head never panics.
fn inspect_scene(scene: &Scene, out: &mut impl Write) -> io::Result<()> {
    // Preserve the original inspect format; propagating I/O errors avoids println! panics.
    writeln!(out, "objects={}", scene.shapes().len())?;
    for s in scene.shapes() {
        writeln!(
            out,
            "id={} kind={:?} x={} y={} width={} height={} angle={} group={:?} style={:?} text={:?}",
            s.id,
            s.kind,
            s.bounds.x0,
            s.bounds.y0,
            s.bounds.width(),
            s.bounds.height(),
            s.angle,
            scene.group_of(s.id),
            scene.style(s.id),
            scene.text(s.id)
        )?;
        // Report persistent bindings only for connected arrows, keeping ordinary inspect output unchanged.
        let anchors = scene.attachments(s.id);
        if anchors != [None, None] {
            writeln!(
                out,
                "attachments id={} start={:?} end={:?}",
                s.id, anchors[0], anchors[1]
            )?;
        }
        // Print cells by row and column so automation can identify editable cells.
        if let Some(table) = scene.table(s.id) {
            for row in 0..table.rows() {
                for col in 0..table.columns() {
                    writeln!(
                        out,
                        "cell id={} row={} column={} text={:?}",
                        s.id,
                        row,
                        col,
                        table.cell(row, col)
                    )?;
                }
            }
        }
    }
    // Flush explicitly so downstream failures can be handled by Inspect.
    out.flush()
}

/// A successful file commit must never turn into a false failure because its acknowledgement
/// cannot be delivered. Automation must inspect the saved drawing before retrying an uncertain command.
fn report_committed(write: impl FnOnce(&mut io::StdoutLock<'_>) -> io::Result<()>) {
    let mut out = io::stdout().lock();
    // The file is already committed: acknowledgement failure must not invite a duplicate retry.
    let _ = write(&mut out).and_then(|_| out.flush());
}

/// Dispatch each parsed command and return its operation status to the process entry point.
fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::New { file, force } => {
            let path = drawcraft_storage::native_path(&file);
            // Canonicalize only the parent; following the final entry would hide a symbolic link.
            let resolved = files::destination(&path)?;
            // Forced recreation participates in the same lock as edits of the existing document.
            let lock = files::lock_drawing(&resolved)?;
            // Reject unsafe entries early, then enforce no-overwrite atomically at publication.
            files::check_destination(&resolved, force)?;
            // Only explicit --force permits the original atomic replacement path.
            if force {
                drawcraft_storage::save(&resolved, &Scene::default())?;
            } else {
                drawcraft_storage::save_new(&resolved, &Scene::default())?;
            }
            // Release before reporting so a slow output consumer cannot hold the writer lock.
            drop(lock);
            // Report the requested path after successful publication, not before it.
            report_committed(|out| writeln!(out, "created {}", path.display()));
        }
        Command::Inspect { file } => {
            let scene = drawcraft_storage::load(&file)?;
            // A reader such as head may close stdout deliberately; treat that as normal termination.
            let mut out = io::stdout().lock();
            match inspect_scene(&scene, &mut out) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Command::Edit { file, operation } => {
            // Resolve aliases before locking so two paths to the same drawing cannot race.
            let path = files::existing_drawing(&file)?;
            let lock = files::lock_drawing(&path)?;
            // Load after locking so another CLI cannot overwrite the scene between load and save.
            let mut engine = open_engine(&path)?;
            let id = apply(&mut engine, operation)?;
            drawcraft_storage::save(&path, engine.scene())?;
            // Saving is complete; release the lock independently of stdout.
            drop(lock);
            // Preserve the acknowledgement format only after the edit is saved.
            report_committed(|out| match id {
                Some(id) => writeln!(out, "id={id}"),
                None => writeln!(out, "ok"),
            });
        }
        Command::Apply { file, script } => {
            // Hold the same lock across loading, all edits and the final atomic save.
            let path = files::existing_drawing(&file)?;
            let lock = files::lock_drawing(&path)?;
            let mut engine = open_engine(&path)?;
            // Stdin and files use the same literal parser and atomic batch semantics.
            let input: Box<dyn BufRead> = if script == Path::new("-") {
                Box::new(io::stdin().lock())
            } else {
                Box::new(BufReader::new(
                    fs::File::open(script).map_err(|e| e.to_string())?,
                ))
            };
            // Collect IDs until the batch succeeds; failed scripts must not announce saved objects.
            let mut ids = Vec::new();
            let mut count = 0usize;
            for (index, line) in input.lines().enumerate() {
                let line = line.map_err(|e| e.to_string())?;
                if line.trim().is_empty() || line.starts_with('#') {
                    continue;
                }
                // No shell execution: each tab is one literal argument; whitespace within text is retained.
                let op = EditLine::try_parse_from(std::iter::once("edit").chain(line.split('\t')))
                    .map_err(|e| format!("Line {}: {e}", index + 1))?
                    .operation;
                if let Some(id) =
                    apply(&mut engine, op).map_err(|e| format!("Line {}: {e}", index + 1))?
                {
                    ids.push(id);
                }
                count += 1;
            }
            // An empty script has no meaningful transaction to publish.
            if count == 0 {
                return Err("No edit commands".into());
            }
            // Every command must succeed before replacing the existing file.
            drawcraft_storage::save(&path, engine.scene())?;
            // Saving is complete; release the lock independently of stdout.
            drop(lock);
            // Emit IDs and count only after publishing the complete batch.
            report_committed(|out| {
                for id in ids {
                    writeln!(out, "id={id}")?;
                }
                writeln!(out, "applied={count}")
            });
        }
        Command::Export {
            file,
            output,
            all,
            id,
            transparent,
            dark,
            scale,
            embed_scene,
            force,
        } => {
            let scene = drawcraft_storage::load(&file)?;
            // Explicit object IDs give the headless caller the same selection-based export as the UI.
            let selected = if all { scene } else { scene.fragment(&id)? };
            let format = match output.extension().and_then(|e| e.to_str()) {
                Some("png") => Format::Png,
                Some("svg") => Format::Svg,
                _ => return Err("Export filename must end in .png or .svg".into()),
            };
            // Inspect the actual output directory entry, preserving existing shortcuts.
            let path = files::destination(&output)?;
            files::check_destination(&path, force)?;
            // Both output policies use the same requested appearance and embedded-scene options.
            let options = Options {
                background: !transparent,
                dark,
                scale,
                embed_scene,
            };
            // The exclusive writer checks at publication, not just before the costly render.
            if force {
                drawcraft_export::save(&path, &selected, format, options)?;
            } else {
                drawcraft_export::save_new(&path, &selected, format, options)?;
            }
            // The image is complete; a closed output pipe cannot invalidate it.
            report_committed(|out| writeln!(out, "exported {}", output.display()));
        }
    }
    Ok(())
}
/// Return stable exit codes for automation; report errors without panicking on closed stderr.
fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // An unavailable diagnostic stream must not panic on invalid input.
            let _ = writeln!(io::stderr().lock(), "Error: {error}");
            ExitCode::FAILURE
        }
    }
}
