//! Native DrawCraft files: versioned Serde JSON, validated loading and atomic saving.
use drawcraft_scene::Scene;
// The reusable-object catalog has its own versioned envelope.
pub mod library;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// File version is independent of the app version.
const VERSION: u32 = 1;
const FORMAT: &str = "drawcraft";
const MAX_BYTES: u64 = 512 * 1024 * 1024;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// The borrowed envelope avoids cloning the document during serialization.
#[derive(Serialize)]
struct SavedDocument<'a> {
    format: &'static str,
    version: u32,
    scene: &'a Scene,
}

/// The owned envelope is isolated from the running document until validation succeeds.
#[derive(Deserialize)]
struct LoadedDocument {
    format: String,
    version: u32,
    scene: Scene,
}

/// Serialize the same versioned native document without choosing a filesystem path.
pub fn encode(scene: &Scene) -> Result<Vec<u8>, String> {
    scene.validate()?;
    let bytes = serde_json::to_vec(&SavedDocument {
        format: FORMAT,
        version: VERSION,
        scene,
    })
    .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Drawing exceeds the native file limit".into());
    }
    Ok(bytes)
}

/// Append the native extension once, retaining all characters of the chosen filename.
pub fn native_path(path: &Path) -> PathBuf {
    if path.extension().is_some_and(|e| e == "drawcraft") {
        return path.to_owned();
    }
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("drawcraft"))
    {
        return path.with_extension("drawcraft");
    }
    let mut name = path.as_os_str().to_owned();
    name.push(".drawcraft");
    PathBuf::from(name)
}

/// Write a sibling temporary file, flush it fully, then replace the destination atomically.
/// Failed writes never truncate an existing drawing.
pub fn save(path: &Path, scene: &Scene) -> Result<(), String> {
    scene.validate()?;
    if path.extension().is_none_or(|e| e != "drawcraft") {
        return Err("Choose a filename ending in .drawcraft".into());
    }
    write_atomic(
        path,
        &SavedDocument {
            format: FORMAT,
            version: VERSION,
            scene,
        },
    )
}

/// Share atomic replacement and size validation between document and Library files.
fn write_atomic(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (temp, file) = loop {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".drawcraft-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let result = (|| {
        let mut writer = BufWriter::new(file);
        serde_json::to_writer(&mut writer, value).map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        if writer
            .get_ref()
            .metadata()
            .map_err(|e| e.to_string())?
            .len()
            > MAX_BYTES
        {
            return Err("Drawing exceeds the 512 MiB native file limit".into());
        }
        writer.get_ref().sync_all().map_err(|e| e.to_string())?;
        drop(writer);
        fs::rename(&temp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Load the complete editable scene; reject malformed input and unsupported versions.
pub fn load(path: &Path) -> Result<Scene, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() || info.len() > MAX_BYTES {
        return Err("Not a regular DrawCraft file, or file exceeds 512 MiB".into());
    }
    let document: LoadedDocument =
        serde_json::from_reader(BufReader::new(file)).map_err(|e| e.to_string())?;
    if document.format != FORMAT || document.version != VERSION {
        return Err("Unsupported DrawCraft file format or version".into());
    }
    document.scene.validate()?;
    Ok(document.scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::{ImageAsset, Point, Rect, ShapeKind, segment::Segment, table::Table};

    /// Each test owns a separate directory and removes only its own temporary files.
    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "drawcraft-test-{}-{}",
                std::process::id(),
                TEMP_ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The full editable scene (not only rendered pixels) survives a native file round trip.
    #[test]
    fn mixed_document_round_trip_and_overwrite() {
        let folder = TestDir::new();
        let path = native_path(&folder.0.join("class notes"));
        let mut scene = Scene::default();
        let rect = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(1.25, 2.75, 51.2, 79.9))
            .unwrap();
        assert!(scene.set_shape_angle(rect.id, 0.12345678901234567));
        // Non-default appearance must survive the exact editable-scene round trip.
        assert!(scene.set_style(
            rect.id,
            drawcraft_scene::ObjectStyle {
                stroke: Some([25, 113, 194, 255]),
                fill: Some([255, 203, 203, 255]),
                width: 4.,
                rounded: true,
                opacity: 65,
                pattern: drawcraft_scene::style::FillPattern::Crosshatch,
                ..Default::default()
            }
        ));

        let arrow = scene
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: Point::new(10., 15.),
                    end: Point::new(200., 220.),
                },
            )
            .unwrap();
        assert!(scene.set_polyline(
            arrow.id,
            &[
                Point::new(10., 15.),
                Point::new(100., 50.),
                Point::new(200., 220.)
            ]
        ));
        scene
            .add_pen(vec![
                Point::new(120., 15.),
                Point::new(160., 50.),
                Point::new(180., 20.),
            ])
            .unwrap();
        scene
            .add_text(
                "Unicode αβ\nDrawCraft".into(),
                Rect::new(200., 20., 320., 60.),
            )
            .unwrap();
        let image = scene
            .add_image(
                ImageAsset::from_rgba(2, 1, vec![255, 128, 0, 128, 0, 0, 255, 255]).unwrap(),
                Rect::new(310., 20., 390., 70.),
            )
            .unwrap();
        let table = scene
            .add_table(Table::new(3, 3).unwrap(), Rect::new(10., 300., 250., 405.))
            .unwrap();
        let measure = |s: &str, _: Option<f64>| (s.len() as f64 * 10., 20.);
        assert!(scene.update_table(table.id, |t| t.edit(1, 2, "editable cell".into(), measure)));
        assert!(scene.update_table(table.id, |t| t.resize_column(2, 55., measure)));
        save(&path, &scene).unwrap();
        assert_eq!(path.file_name().unwrap(), "class notes.drawcraft");
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, scene);
        assert_eq!(
            loaded.image(image.id).unwrap().pixels(),
            scene.image(image.id).unwrap().pixels()
        );
        assert_eq!(
            loaded.table(table.id).unwrap().cell(1, 2),
            Some("editable cell")
        );
        // Save again to the same destination, proving replacement does not append or duplicate.
        scene.remove_shape(rect.id);
        save(&path, &scene).unwrap();
        assert_eq!(load(&path).unwrap(), scene);
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
        let next = scene
            .add_shape(ShapeKind::Circle, Rect::new(0., 0., 20., 20.))
            .unwrap();
        let loaded_next = load(&path)
            .unwrap()
            .add_shape(ShapeKind::Circle, Rect::new(0., 0., 20., 20.))
            .unwrap();
        assert_eq!(next.id, loaded_next.id);
    }

    /// Native files preserve the user-chosen standalone text width policy.
    #[test]
    fn wrapped_text_round_trip() {
        let folder = TestDir::new();
        let path = folder.0.join("wrapped.drawcraft");
        let mut scene = Scene::default();
        let text = scene
            .add_text("Wrapped text".into(), Rect::new(10., 10., 50., 100.))
            .unwrap();
        assert!(scene.set_text_wrap(text.id, true));
        save(&path, &scene).unwrap();
        let restored = load(&path).unwrap();
        assert!(restored.text_wraps(text.id));
        assert_eq!(restored, scene);
    }

    /// Unknown versions, truncated data and invalid payloads are rejected.
    #[test]
    fn malformed_and_future_files_are_rejected() {
        let folder = TestDir::new();
        let path = folder.0.join("broken.drawcraft");
        let mut scene = Scene::default();
        scene
            .add_text("hello".into(), Rect::new(1., 1., 50., 50.))
            .unwrap();
        save(&path, &scene).unwrap();
        let mut json: serde_json::Value =
            serde_json::from_reader(File::open(&path).unwrap()).unwrap();
        json["version"] = serde_json::json!(999);
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(load(&path).is_err());
        json["version"] = serde_json::json!(1);
        json["scene"]["texts"] = serde_json::json!({});
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        assert!(load(&path).is_err());
        fs::write(&path, b"{").unwrap();
        assert!(load(&path).is_err());
    }

    /// An older DrawCraft/Excalidraw JSON document is intentionally not accepted.
    #[test]
    fn rejects_old_document_format() {
        let folder = TestDir::new();
        let path = folder.0.join("old.drawcraft");
        fs::write(
            &path,
            br#"{"type":"excalidraw","version":2,"source":"drawcraft","elements":[]}"#,
        )
        .unwrap();
        assert!(load(&path).is_err());
    }

    /// File names retain dots and always end with exactly the native extension.
    #[test]
    fn filename_extension() {
        assert_eq!(
            native_path(Path::new("week.1")),
            PathBuf::from("week.1.drawcraft")
        );
        assert_eq!(
            native_path(Path::new("file.drawcraft")),
            PathBuf::from("file.drawcraft")
        );
        assert_eq!(
            native_path(Path::new("file.DRAWCRAFT")),
            PathBuf::from("file.drawcraft")
        );
    }

    /// Native Serde JSON preserves group membership, and old files without groups stay valid.
    #[test]
    fn grouped_document_round_trip_and_invalid_membership() {
        let folder = TestDir::new();
        let path = folder.0.join("group.drawcraft");
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 20., 20.))
            .unwrap();
        let b = scene
            .add_shape(ShapeKind::Circle, Rect::new(40., 0., 60., 20.))
            .unwrap();
        save(&path, &scene).unwrap();
        assert_eq!(load(&path).unwrap(), scene);
        assert!(scene.group_shapes(&[a.id, b.id]));
        save(&path, &scene).unwrap();
        assert_eq!(load(&path).unwrap(), scene);
        let mut invalid: serde_json::Value =
            serde_json::from_reader(File::open(&path).unwrap()).unwrap();
        invalid["scene"]["groups"] = serde_json::json!([[a.id, 999999]]);
        fs::write(&path, serde_json::to_vec(&invalid).unwrap()).unwrap();
        assert!(load(&path).is_err());
    }
}
