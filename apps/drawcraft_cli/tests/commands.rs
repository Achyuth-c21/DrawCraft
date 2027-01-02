//! Exercise the actual executable and the real native document codec, not a mocked CLI.
use drawcraft_scene::ShapeKind;
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Workspace(PathBuf);
impl Workspace {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "drawcraft-cli-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_drawcraft-cli"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn fail(&self, args: &[&str]) {
        let out = self.run(args);
        assert!(!out.status.success(), "{args:?} unexpectedly succeeded");
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// New bundled face names must persist through real CLI edits and native decoding.
#[test]
fn bundled_display_fonts_survive_native_round_trip() {
    use drawcraft_scene::style::TextFamily;
    let w = Workspace::new();
    w.ok(&["new", "fonts"]);
    for (id, name, family) in [
        ("1", "agbalumo", TextFamily::Agbalumo),
        ("2", "chewy", TextFamily::Chewy),
        ("3", "montez", TextFamily::Montez),
        ("4", "playwrite-es", TextFamily::PlaywriteEs),
    ] {
        w.ok(&["edit", "fonts.drawcraft", "text", "10", "20", name]);
        w.ok(&[
            "edit",
            "fonts.drawcraft",
            "style",
            id,
            "--font-family",
            name,
            "--font-size",
            "48",
        ]);
        let scene = drawcraft_storage::load(&w.file("fonts.drawcraft")).unwrap();
        let style = scene.style(id.parse().unwrap());
        assert_eq!(style.text.family, family);
        assert_eq!(style.text.size, 48.);
    }
}

#[test]
fn real_drawing_commands_and_exports() {
    let w = Workspace::new();
    assert_eq!(w.ok(&["new", "circuit"]), "created circuit.drawcraft\n");
    assert_eq!(w.ok(&["inspect", "circuit.drawcraft"]), "objects=0\n");
    assert_eq!(
        w.ok(&[
            "edit",
            "circuit.drawcraft",
            "shape",
            "rectangle",
            "-20",
            "10",
            "90",
            "60"
        ]),
        "id=1\n"
    );
    assert_eq!(
        w.ok(&["edit", "circuit.drawcraft", "line", "0", "10", "40", "10"]),
        "id=2\n"
    );
    assert_eq!(
        w.ok(&["edit", "circuit.drawcraft", "arrow", "0", "20", "90", "45"]),
        "id=3\n"
    );
    assert_eq!(
        w.ok(&[
            "edit",
            "circuit.drawcraft",
            "text",
            "10",
            "90",
            "Voltage $V=IR$ αβ"
        ]),
        "id=4\n"
    );
    assert_eq!(
        w.ok(&[
            "edit",
            "circuit.drawcraft",
            "pen",
            "--",
            "-5,0",
            "4,15",
            "25,10"
        ]),
        "id=5\n"
    );
    fs::write(w.file("tiny.ppm"), b"P6\n1 1\n255\n\xff\x00\x00").unwrap();
    assert_eq!(
        w.ok(&[
            "edit",
            "circuit.drawcraft",
            "image",
            "tiny.ppm",
            "100",
            "100"
        ]),
        "id=6\n"
    );
    assert_eq!(
        w.ok(&[
            "edit",
            "circuit.drawcraft",
            "table",
            "2",
            "3",
            "80",
            "150",
            "300",
            "100"
        ]),
        "id=7\n"
    );
    w.ok(&[
        "edit",
        "circuit.drawcraft",
        "cell",
        "7",
        "1",
        "2",
        "resistor",
    ]);
    w.ok(&["edit", "circuit.drawcraft", "resize", "1", "120", "80"]);
    w.ok(&[
        "edit",
        "circuit.drawcraft",
        "style",
        "1",
        "--stroke",
        "#334455",
        "--fill",
        "#ffee88",
        "--width",
        "3",
        "--opacity",
        "80",
        "--line",
        "dashed",
    ]);
    w.ok(&[
        "edit",
        "circuit.drawcraft",
        "style",
        "4",
        "--font-size",
        "30",
        "--font-family",
        "rouge-script",
    ]);
    w.ok(&["edit", "circuit.drawcraft", "group", "1", "2"]);
    let path = w.file("circuit.drawcraft");
    let before = drawcraft_storage::load(&path).unwrap();
    w.ok(&["edit", "circuit.drawcraft", "move", "1", "-15", "25"]);
    let scene = drawcraft_storage::load(&path).unwrap();
    for id in [1, 2] {
        let a = before.shapes().iter().find(|s| s.id == id).unwrap();
        let b = scene.shapes().iter().find(|s| s.id == id).unwrap();
        assert_eq!(b.bounds.x0, a.bounds.x0 - 15.);
        assert_eq!(b.bounds.y0, a.bounds.y0 + 25.);
    }
    assert_eq!(scene.shapes().len(), 7);
    assert_eq!(scene.shapes()[0].kind, ShapeKind::Rectangle);
    assert_eq!(scene.shapes()[0].bounds.width(), 120.);
    assert_eq!(scene.style(1).stroke, Some([0x33, 0x44, 0x55, 0xff]));
    assert_eq!(scene.text(4), Some("Voltage $V=IR$ αβ"));
    // The new font must survive native save/open and export, not only the UI.
    assert_eq!(
        scene.style(4).text.family,
        drawcraft_scene::style::TextFamily::RougeScript
    );
    assert_eq!(scene.style(4).text.size, 30.);
    assert_eq!(scene.table(7).unwrap().cell(1, 2), Some("resistor"));
    assert_eq!(scene.group_of(1), Some([1, 2].as_slice()));
    assert!(
        w.ok(&["inspect", "circuit.drawcraft"])
            .contains("Voltage $V=IR$ αβ")
    );
    w.ok(&[
        "export",
        "circuit.drawcraft",
        "selection.svg",
        "--id",
        "1,2",
        "--transparent",
        "--embed-scene",
    ]);
    let svg = fs::read_to_string(w.file("selection.svg")).unwrap();
    assert!(svg.contains("<svg") && svg.contains("drawcraft-scene") && !svg.contains("<image"));
    w.ok(&[
        "export",
        "circuit.drawcraft",
        "all.png",
        "--all",
        "--scale",
        "2",
    ]);
    assert!(
        fs::read(w.file("all.png"))
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );
    w.ok(&["edit", "circuit.drawcraft", "ungroup", "1"]);
    w.ok(&["edit", "circuit.drawcraft", "delete", "2"]);
    let after = drawcraft_storage::load(&path).unwrap();
    assert!(after.group_of(1).is_none());
    assert!(after.shapes().iter().all(|s| s.id != 2));
}

#[test]
fn batch_saves_once_or_not_at_all() {
    let w = Workspace::new();
    w.ok(&["new", "batch.drawcraft"]);
    let path = w.file("batch.drawcraft");
    let original = fs::read(&path).unwrap();
    fs::write(
        w.file("bad.tsv"),
        "shape\trectangle\t0\t0\t20\t20\ndelete\t999\n",
    )
    .unwrap();
    w.fail(&["apply", "batch.drawcraft", "bad.tsv"]);
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::write(
        w.file("good.tsv"),
        "# DrawCraft edits\nshape\tcircle\t0\t0\t40\t40\ntext\t50\t20\tHello αβ\nmove\t1\t5\t7\n",
    )
    .unwrap();
    assert_eq!(
        w.ok(&["apply", "batch.drawcraft", "good.tsv"]),
        "id=1\nid=2\napplied=3\n"
    );
    let scene = drawcraft_storage::load(&path).unwrap();
    assert_eq!(scene.shapes().len(), 2);
    assert_eq!(scene.text(2), Some("Hello αβ"));
    assert_eq!(scene.shapes()[0].bounds.x0, 5.);
}

#[test]
fn invalid_input_and_existing_files_are_safe() {
    let w = Workspace::new();
    w.ok(&["new", "source.drawcraft"]);
    let source = w.file("source.drawcraft");
    let before = fs::read(&source).unwrap();
    w.fail(&[]);
    w.fail(&["inspect", "missing.drawcraft"]);
    w.fail(&["new", "source.drawcraft"]);
    w.fail(&[
        "edit",
        "source.drawcraft",
        "shape",
        "rectangle",
        "0",
        "0",
        "0",
        "20",
    ]);
    w.fail(&["edit", "source.drawcraft", "delete", "99"]);
    w.fail(&["export", "source.drawcraft", "empty.png"]);
    w.fail(&["export", "source.drawcraft", "empty.png", "--all"]);
    assert!(!w.file("empty.png").exists());
    assert_eq!(fs::read(&source).unwrap(), before);
    fs::write(w.file("bad.drawcraft"), "not a drawing").unwrap();
    w.fail(&[
        "edit",
        "bad.drawcraft",
        "shape",
        "rectangle",
        "0",
        "0",
        "20",
        "20",
    ]);
    assert_eq!(fs::read(w.file("bad.drawcraft")).unwrap(), b"not a drawing");
    w.ok(&[
        "edit",
        "source.drawcraft",
        "shape",
        "circle",
        "0",
        "0",
        "20",
        "20",
    ]);
    fs::write(w.file("existing.svg"), "keep").unwrap();
    w.fail(&["export", "source.drawcraft", "existing.svg", "--all"]);
    assert_eq!(fs::read(w.file("existing.svg")).unwrap(), b"keep");
}

/// A second process must fail before loading a stale snapshot, and can retry after release.
#[test]
fn concurrent_cli_writers_fail_without_losing_data() {
    let w = Workspace::new();
    w.ok(&["new", "shared.drawcraft"]);
    w.ok(&["edit", "shared.drawcraft", "text", "0", "0", "Original"]);
    let path = w.file("shared.drawcraft");
    // Preserve exact committed bytes, not just the number of visible objects.
    let before = fs::read(&path).unwrap();
    // Simulate the first CLI transaction holding its stable lock while waiting for input.
    let lock = fs::OpenOptions::new()
        .write(true)
        .open(w.file(".drawcraft-locks/shared.drawcraft"))
        .unwrap();
    lock.try_lock().unwrap();
    // Exercise each CLI writer, including a complete batch and explicitly forced recreation.
    fs::write(w.file("edits.tsv"), "text\t100\t0\tSecond\n").unwrap();
    for args in [
        vec!["edit", "shared.drawcraft", "text", "100", "0", "Second"],
        vec!["apply", "shared.drawcraft", "edits.tsv"],
        vec!["new", "shared.drawcraft", "--force"],
    ] {
        // A competing process must fail without reporting a successful change.
        let result = w.run(&args);
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("write lock"));
        assert_eq!(fs::read(&path).unwrap(), before);
    }
    // OS drops the lock automatically when its owner closes the file.
    drop(lock);
    w.ok(&["edit", "shared.drawcraft", "text", "100", "0", "Second"]);
    // Reopening proves the original and retried addition survive the lock lifecycle.
    let saved = drawcraft_storage::load(&path).unwrap();
    assert_eq!(saved.text(1), Some("Original"));
    assert_eq!(saved.text(2), Some("Second"));
}

/// A shortcut must still point to the updated original drawing, not become a separate file.
#[cfg(unix)]
#[test]
fn symlink_edits_preserve_the_link_and_no_clobber_refuses_links() {
    use std::os::unix::fs::symlink;
    let w = Workspace::new();
    w.ok(&["new", "target.drawcraft"]);
    let target = w.file("target.drawcraft");
    let link = w.file("alias.drawcraft");
    // Set up two names for one drawing to reproduce the previous link-replacement bug.
    symlink(&target, &link).unwrap();
    let lock = fs::OpenOptions::new()
        .write(true)
        .open(w.file(".drawcraft-locks/target.drawcraft"))
        .unwrap();
    lock.try_lock().unwrap();
    // An alias must not bypass the original drawing's lock.
    w.fail(&["edit", "alias.drawcraft", "text", "0", "0", "Locked"]);
    assert_eq!(drawcraft_storage::load(&target).unwrap().shapes().len(), 0);
    drop(lock);
    w.ok(&["edit", "alias.drawcraft", "text", "0", "0", "Via shortcut"]);
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(
        drawcraft_storage::load(&target).unwrap().text(1),
        Some("Via shortcut")
    );
    // New and export never replace a symlink, even with an explicit overwrite flag.
    // A broken link is still a directory entry, even though its target does not exist.
    let missing = w.file("missing.drawcraft");
    let dangling = w.file("dangling.drawcraft");
    symlink(&missing, &dangling).unwrap();
    w.fail(&["new", "dangling.drawcraft"]);
    w.fail(&["new", "dangling.drawcraft", "--force"]);
    assert_eq!(fs::read_link(&dangling).unwrap(), missing);
    assert!(!missing.exists());
    // The exporter must enforce the same rule for image destinations.
    let png_target = w.file("missing.png");
    let png_link = w.file("alias.png");
    symlink(&png_target, &png_link).unwrap();
    w.fail(&["export", "target.drawcraft", "alias.png", "--all"]);
    w.fail(&[
        "export",
        "target.drawcraft",
        "alias.png",
        "--all",
        "--force",
    ]);
    assert_eq!(fs::read_link(&png_link).unwrap(), png_target);
    assert!(!png_target.exists());
}

/// Saving is the transaction boundary, not writing its acknowledgement to a pipe.
/// A disconnected output consumer must not provoke a duplicate edit on an automatic retry.
#[test]
fn closed_stdout_does_not_turn_successful_edit_into_a_panic() {
    use std::{io, process::Stdio};
    let w = Workspace::new();
    w.ok(&["new", "source.drawcraft"]);
    let run_closed = |args: &[&str]| {
        // Close the reader first to deterministically reproduce broken stdout.
        let (reader, writer) = io::pipe().unwrap();
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_drawcraft-cli"))
            .current_dir(&w.0)
            .args(args)
            .stdout(Stdio::from(writer))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        // Saving already succeeded (or Inspect exited normally), so success must not become a panic.
        assert!(output.status.success(), "{args:?}: {:?}", output.stderr);
    };
    // Exercise committed mutations and read-only output without an acknowledgement consumer.
    run_closed(&["edit", "source.drawcraft", "text", "0", "0", "Saved once"]);
    run_closed(&["inspect", "source.drawcraft"]);
    run_closed(&["export", "source.drawcraft", "output.png", "--all"]);
    assert_eq!(
        drawcraft_storage::load(&w.file("source.drawcraft"))
            .unwrap()
            .shapes()
            .len(),
        1
    );
    assert!(
        fs::read(w.file("output.png"))
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );
}

/// Both commands are separate processes, proving native CBOR persists the endpoint references.
#[test]
fn connector_roundtrip_and_export() {
    let w = Workspace::new();
    w.ok(&["new", "connected.drawcraft"]);
    let file = "connected.drawcraft";
    w.ok(&["edit", file, "shape", "rectangle", "0", "0", "100", "100"]);
    w.ok(&["edit", file, "shape", "circle", "300", "0", "100", "100"]);
    w.ok(&["edit", file, "arrow", "106", "25", "294", "50"]);
    let scene = drawcraft_storage::load(&w.file(file)).unwrap();
    assert_eq!(scene.attachments(3)[0].unwrap().target, 1);
    assert_eq!(scene.attachments(3)[0].unwrap().offset, 0.25);
    assert_eq!(scene.attachments(3)[1].unwrap().target, 2);
    w.ok(&["edit", file, "move", "1", "50", "30"]);
    let scene = drawcraft_storage::load(&w.file(file)).unwrap();
    let points = scene.segment_points(scene.shapes()[2]);
    assert!(points[0].distance(drawcraft_scene::Point::new(150., 55.)) < 1e-8);
    assert!(points[1].distance(drawcraft_scene::Point::new(300., 50.)) < 1e-8);
    assert!(w.ok(&["inspect", file]).contains("attachments id=3"));
    w.ok(&["export", file, "connected.svg", "--all", "--embed-scene"]);
    w.ok(&["export", file, "connected.png", "--all"]);
    assert!(w.file("connected.svg").is_file() && w.file("connected.png").is_file());
}

/// The actual CLI must fail promptly for special input and lock files, not hang.
#[cfg(unix)]
#[test]
fn special_file_paths_fail_promptly() {
    let w = Workspace::new();
    let pipe = w.file("pipe.drawcraft");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );
    // A timeout distinguishes a failure reported by DrawCraft from an indefinitely blocked open.
    let run = |args: &[&str]| {
        let result = Command::new("timeout")
            .arg("2")
            .arg(env!("CARGO_BIN_EXE_drawcraft-cli"))
            .current_dir(&w.0)
            .args(args)
            .output()
            .unwrap();
        assert_ne!(result.status.code(), Some(124), "{args:?} blocked");
        assert!(!result.status.success(), "{args:?} unexpectedly succeeded");
    };
    run(&["inspect", "pipe.drawcraft"]);
    run(&["export", "pipe.drawcraft", "output.png"]);
    w.ok(&["new", "sample"]);
    let locks = w.file(".drawcraft-locks");
    fs::create_dir_all(&locks).unwrap();
    let lock = locks.join("sample.drawcraft");
    // The new command already created the persistent regular lock; replace only
    // this test fixture after its writer has exited.
    fs::remove_file(&lock).unwrap();
    assert!(Command::new("mkfifo").arg(lock).status().unwrap().success());
    run(&[
        "edit",
        "sample.drawcraft",
        "shape",
        "rectangle",
        "0",
        "0",
        "10",
        "10",
    ]);
    assert_eq!(w.ok(&["inspect", "sample.drawcraft"]), "objects=0\n");
}

#[test]
fn recover_complete_temp_to_new_drawing_never_overwrites_or_deletes() {
    let w = Workspace::new();
    let staged = w.file(".drawcraft-12345-0.tmp");
    let legacy =
        include_bytes!("../../../crates/drawcraft_storage/tests/fixtures/legacy-v1.drawcraft");
    let scene = drawcraft_storage::decode(legacy).unwrap();
    let bytes = drawcraft_storage::encode(&scene).unwrap();
    fs::write(&staged, &bytes).unwrap();
    w.ok(&["recover", ".drawcraft-12345-0.tmp", "recovered"]);
    assert_eq!(
        drawcraft_storage::load(&w.file("recovered.drawcraft")).unwrap(),
        scene
    );
    assert_eq!(fs::read(&staged).unwrap(), bytes);
    w.fail(&["recover", ".drawcraft-12345-0.tmp", "recovered"]);
    assert_eq!(
        drawcraft_storage::load(&w.file("recovered.drawcraft")).unwrap(),
        scene
    );
    let mut damaged = bytes.clone();
    *damaged.last_mut().unwrap() ^= 1;
    fs::write(&staged, &damaged).unwrap();
    w.fail(&["recover", ".drawcraft-12345-0.tmp", "bad"]);
    assert!(!w.file("bad.drawcraft").exists());
    assert_eq!(fs::read(&staged).unwrap(), damaged);
}
