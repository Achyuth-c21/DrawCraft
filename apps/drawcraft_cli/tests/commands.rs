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
