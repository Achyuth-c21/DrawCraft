//! Native DrawCraft files: versioned CBOR, validated loading and atomic saving.
use drawcraft_scene::Scene;
// The reusable-object catalog has its own versioned envelope.
pub mod library;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// File version is independent of the app version.
const VERSION: u32 = 1;
const FORMAT: &str = "drawcraft";
// A fixed binary signature distinguishes native files from textual prototypes.
const HEADER: &[u8; 8] = b"DRAWCBR\0";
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
    // Encode directly into the same binary envelope used by atomic saving and exports.
    let mut bytes = FallibleBuffer(Vec::new());
    write_native(
        &mut bytes,
        &SavedDocument {
            format: FORMAT,
            version: VERSION,
            scene,
        },
    )?;
    Ok(bytes.0)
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
    // Existing desktop saves retain the original replacement policy.
    save_document(path, scene, true)
}

/// Publish a complete new document without ever replacing an existing directory entry.
pub fn save_new(path: &Path, scene: &Scene) -> Result<(), String> {
    // A new CLI drawing must not overwrite a file created after the preliminary check.
    save_document(path, scene, false)
}

/// Keep validation and streaming identical for both replacement and exclusive creation.
fn save_document(path: &Path, scene: &Scene, replace: bool) -> Result<(), String> {
    scene.validate()?;
    let native_suffix = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("drawcraft"));
    // The opener accepts validated native contents, including an alias whose real
    // target has no native suffix. Allow replacement of such an existing document
    // only after validation; a new or unrelated file still needs the proper suffix.
    if !native_suffix && !(replace && load(path).is_ok()) {
        return Err("Choose a filename ending in .drawcraft".into());
    }
    write_atomic(
        path,
        &SavedDocument {
            format: FORMAT,
            version: VERSION,
            scene,
        },
        // Propagate the caller's replacement policy without changing the CBOR envelope.
        replace,
    )
}

/// Share atomic replacement between document and Library files without an arbitrary size cap.
fn write_atomic(path: &Path, value: &impl Serialize, replace: bool) -> Result<(), String> {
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
        // Store the binary header and CBOR payload before syncing and replacing the file.
        write_native(&mut writer, value)?;
        writer.flush().map_err(|e| e.to_string())?;
        writer.get_ref().sync_all().map_err(|e| e.to_string())?;
        drop(writer);
        // Apply the selected policy only after the complete payload is flushed and synced.
        publish_atomic(&temp, path, replace)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Publish a fully written sibling temporary file. For exclusive creation, linking
/// is atomic and refuses every existing entry, including dangling symbolic links.
/// If the filesystem cannot link files, fail closed rather than risking replacement.
pub fn publish_atomic(temp: &Path, path: &Path, replace: bool) -> Result<(), String> {
    // Explicit replacement is for regular files only. Renaming over a symlink
    // destroys the link itself, not its target; reject special entries immediately
    // before publication so desktop and CLI share the same replacement policy.
    if replace {
        match fs::symlink_metadata(path) {
            Ok(info) if !info.is_file() => return Err("Destination is not a regular file".into()),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        return fs::rename(temp, path).map_err(|e| e.to_string());
    }
    // Exclusive link creation fails if any entry exists, closing the check/save race.
    fs::hard_link(temp, path).map_err(|e| {
        // Report collisions separately so automation knows the existing file was preserved.
        if e.kind() == io::ErrorKind::AlreadyExists {
            "Destination already exists; use --force to replace it".to_owned()
        } else {
            format!("Cannot publish without replacing an existing file: {e}")
        }
    })?;
    // The destination is already complete; cleanup failure must not report a failed save.
    let _ = fs::remove_file(temp);
    Ok(())
}

/// Native exports that require a complete in-memory payload reserve capacity fallibly.
/// File saving does not use this buffer: the encoder streams directly to disk.
struct FallibleBuffer(Vec<u8>);
impl Write for FallibleBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.try_reserve(bytes.len()).map_err(io::Error::other)?;
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Write the signature and CBOR directly. The machine's storage capacity, not a fixed
/// application size cutoff, determines whether a native save can complete.
fn write_native(mut writer: impl Write, value: &impl Serialize) -> Result<(), String> {
    writer.write_all(HEADER).map_err(|e| e.to_string())?;
    ciborium::into_writer(value, writer).map_err(|e| e.to_string())
}

/// Acquire a persistent regular lock entry without waiting for another writer.
/// The caller retains the handle through the complete read/modify/write transaction.
pub fn try_lock_file(path: &Path) -> Result<File, String> {
    // A write-open of a FIFO blocks before try_lock can enforce its fail-fast contract.
    // Reject special entries and aliases before open; cooperating writers never unlink the entry.
    match fs::symlink_metadata(path) {
        Ok(info) if !info.is_file() => return Err("Write lock is not a regular file".into()),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| e.to_string())?;
    // Confirm the actual opened entry is a regular file before locking it.
    if !lock.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Write lock is not a regular file".into());
    }
    lock.try_lock()
        .map_err(|e| format!("Cannot acquire write lock; another writer may be active: {e}"))?;
    Ok(lock)
}

/// Stream exactly one native document; reject legacy text, truncation and trailing data.
fn read_native<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    // A named pipe blocks in File::open before a descriptor can be inspected.
    // Reject special paths first, then validate the actual opened descriptor as well.
    if !fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err("Not a regular DrawCraft file".into());
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() {
        return Err("Not a regular DrawCraft file".into());
    }
    // Do not preallocate a whole file or impose an arbitrary file-size limit.
    read_native_from(BufReader::new(file))
}

/// Validate the same native envelope from files or in-memory clipboard data.
fn read_native_from<T: DeserializeOwned>(mut reader: impl Read) -> Result<T, String> {
    let mut header = [0; HEADER.len()];
    reader
        .read_exact(&mut header)
        .map_err(|_| "Missing DrawCraft binary header".to_owned())?;
    if &header != HEADER {
        return Err("Not a supported DrawCraft binary file".into());
    }
    let document = ciborium::from_reader(&mut reader).map_err(|e| e.to_string())?;
    // Reject appended bytes rather than silently treating corrupt or concatenated files as valid.
    if reader.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
        return Err("Unexpected trailing drawing data".into());
    }
    Ok(document)
}

/// Load the complete editable scene; reject malformed input and unsupported versions.
pub fn load(path: &Path) -> Result<Scene, String> {
    validate_document(read_native(path)?)
}

/// Decode an editable native scene from bytes without a temporary file.
pub fn decode(bytes: &[u8]) -> Result<Scene, String> {
    validate_document(read_native_from(bytes)?)
}

/// Both clipboard and disk input must pass version and scene validation.
fn validate_document(document: LoadedDocument) -> Result<Scene, String> {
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

    /// Linux named pipes must be rejected without waiting for another process to open them.
    #[cfg(unix)]
    #[test]
    fn special_paths_fail_before_opening() {
        let dir = TestDir::new();
        let path = dir.0.join("pipe.drawcraft");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        for library in [false, true] {
            let path = path.clone();
            let (send, receive) = std::sync::mpsc::channel();
            // A bounded wait detects the original blocked-open bug rather than hanging the test.
            std::thread::spawn(move || {
                let result = if library {
                    super::library::load(&path).map(|_| ())
                } else {
                    load(&path).map(|_| ())
                };
                let _ = send.send(result);
            });
            let error = receive
                .recv_timeout(std::time::Duration::from_secs(2))
                .expect("special file open blocked")
                .unwrap_err();
            assert!(error.contains("Not a regular DrawCraft file"), "{error}");
        }
        assert!(load(&dir.0).is_err());
    }

    /// Each test owns a separate directory and removes only its own temporary files.
    pub(super) struct TestDir(pub(super) PathBuf);
    impl TestDir {
        pub(super) fn new() -> Self {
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

    /// A destination created after an earlier existence check must win over a no-clobber publish.
    #[test]
    fn exclusive_publication_keeps_an_existing_destination() {
        let folder = TestDir::new();
        let staged = folder.0.join("staged.tmp");
        let path = folder.0.join("destination.drawcraft");
        // Create a competing destination after staging, as if another writer won the race.
        fs::write(&staged, b"complete new bytes").unwrap();
        fs::write(&path, b"other writer").unwrap();
        // The loser must leave the original destination and completed temporary file intact.
        assert!(publish_atomic(&staged, &path, false).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"other writer");
        assert_eq!(fs::read(&staged).unwrap(), b"complete new bytes");
        // With no competitor, publish the staged bytes and remove the temporary name.
        fs::remove_file(&path).unwrap();
        publish_atomic(&staged, &path, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"complete new bytes");
        assert!(!staged.exists());
    }

    /// In-memory export still returns the same native bytes as the streaming file path.
    #[test]
    fn encoded_export_matches_saved_document() {
        let folder = TestDir::new();
        let path = folder.0.join("same.drawcraft");
        let scene = Scene::default();
        save(&path, &scene).unwrap();
        assert_eq!(encode(&scene).unwrap(), fs::read(&path).unwrap());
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
        assert!(fs::read(&path).unwrap().starts_with(HEADER));
        let original = fs::read(&path).unwrap();
        // Mutate valid binary data rather than testing JSON parse failures.
        let mut value: ciborium::Value = read_native(&path).unwrap();
        *field_mut(&mut value, "version") = ciborium::Value::Integer(999.into());
        write_atomic(&path, &value, true).unwrap(); // Replace the fixture with the next malformed case.
        assert!(load(&path).is_err());
        *field_mut(&mut value, "version") = ciborium::Value::Integer(VERSION.into());
        *field_mut(field_mut(&mut value, "scene"), "texts") = ciborium::Value::Map(vec![]);
        write_atomic(&path, &value, true).unwrap(); // Replace the fixture with the next malformed case.
        assert!(load(&path).is_err());
        fs::write(&path, &original[..original.len() - 1]).unwrap();
        assert!(load(&path).is_err());
        // A valid object followed by extra bytes must not be accepted.
        fs::write(&path, [original.as_slice(), b"x"].concat()).unwrap();
        assert!(load(&path).is_err());
    }

    /// Locate an envelope field when constructing deliberately invalid CBOR fixtures.
    fn field_mut<'a>(value: &'a mut ciborium::Value, name: &str) -> &'a mut ciborium::Value {
        &mut value
            .as_map_mut()
            .unwrap()
            .iter_mut()
            .find(|(key, _)| key.as_text() == Some(name))
            .unwrap()
            .1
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
        fs::write(&path, br#"{"format":"drawcraft","version":1,"scene":{}}"#).unwrap();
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

    /// Native CBOR preserves group membership, including omitted empty group arrays.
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
        let mut invalid: ciborium::Value = read_native(&path).unwrap();
        *field_mut(field_mut(&mut invalid, "scene"), "groups") =
            ciborium::Value::Array(vec![ciborium::Value::Array(vec![
                ciborium::Value::Integer(a.id.into()),
                ciborium::Value::Integer(999999.into()),
            ])]);
        write_atomic(&path, &invalid, true).unwrap(); // Preserve the existing invalid-file fixture behavior.
        assert!(load(&path).is_err());
    }
}

#[cfg(test)]
mod runtime_index_tests {
    use super::*;
    use drawcraft_scene::{DirtyObjects, Rect, ShapeKind};
    #[test]
    fn runtime_index_and_dirty_state_are_not_serialized() {
        let mut scene = Scene::default();
        let a = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 20., 20.))
            .unwrap();
        let bytes = encode(&scene).unwrap();
        assert_eq!(scene.shape(a.id), Some(&a));
        assert_eq!(scene.take_dirty_objects(), DirtyObjects::All);
        assert_eq!(encode(&scene).unwrap(), bytes);
        let mut decoded = decode(&bytes).unwrap();
        assert_eq!(decoded, scene);
        assert_eq!(decoded.take_dirty_objects(), DirtyObjects::All);
        assert_ne!(decoded.object_revision(a.id), scene.object_revision(a.id));
    }
}
