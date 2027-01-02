//! Native DrawCraft files: versioned CBOR, validated loading and atomic saving.
use drawcraft_scene::Scene;
// The reusable-object catalog has its own versioned envelope.
mod integrity;
pub mod library;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// File version is independent of the app version.
const VERSION: u32 = 2;
const LEGACY_VERSION: u32 = 1;
const FORMAT: &str = "drawcraft";
// A fixed binary signature distinguishes native files from textual prototypes.
const LEGACY_HEADER: &[u8; 8] = b"DRAWCBR\0";
const HEADER: &[u8; 8] = b"DRAWCB2\0";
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

/// Recover a complete staged native drawing into a distinct, new file.
/// The original staged bytes are never removed or modified, and an existing
/// destination cannot be replaced. Recovery is explicit, never startup cleanup.
pub fn recover_staged_document(staged: &Path, destination: &Path) -> Result<(), String> {
    let name = staged
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Choose a DrawCraft staged file")?;
    let parts = name
        .strip_prefix(".drawcraft-")
        .and_then(|n| n.strip_suffix(".tmp"))
        .and_then(|n| n.split_once('-'));
    if !parts.is_some_and(|(pid, id)| {
        !pid.is_empty()
            && !id.is_empty()
            && pid.bytes().all(|c| c.is_ascii_digit())
            && id.bytes().all(|c| c.is_ascii_digit())
    }) {
        return Err("Choose a .drawcraft-PID-ID.tmp staged drawing".into());
    }
    if !fs::symlink_metadata(staged)
        .map_err(|e| e.to_string())?
        .is_file()
    {
        return Err("Staged drawing is not a regular file".into());
    }
    let scene = load(staged)?;
    let lock = lock_drawing(destination)?;
    let result = save_new(destination, &scene);
    let _ = lock.unlock();
    result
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
        fs::rename(temp, path).map_err(|e| e.to_string())?;
        sync_published_parent(path);
        return Ok(());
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
    sync_published_parent(path);
    Ok(())
}

// Publication is already visible. A directory-sync failure means durability
// is uncertain, not that an earlier file still exists or a retry is safe.
fn sync_published_parent(path: &Path) {
    #[cfg(unix)]
    {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if let Err(error) = File::open(parent).and_then(|dir| dir.sync_all()) {
            eprintln!("DrawCraft file published; parent directory sync failed: {error}");
        }
    }
    #[cfg(not(unix))]
    let _ = path;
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
    let mut checked = integrity::ChecksumWriter::new(&mut writer);
    ciborium::into_writer(value, &mut checked).map_err(|e| e.to_string())?;
    let checksum = checked.checksum();
    writer
        .write_all(&checksum.to_be_bytes())
        .map_err(|e| e.to_string())
}

/// The same stable sibling lock for desktop and CLI drawing writers.
/// Canonicalizing the parent makes directory aliases cooperate.
pub fn lock_drawing(path: &Path) -> Result<File, String> {
    let name = path.file_name().ok_or("Drawing has no name")?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let directory = parent
        .canonicalize()
        .map_err(|e| e.to_string())?
        .join(".drawcraft-locks");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    if !fs::symlink_metadata(&directory)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("Drawing lock directory is not a regular directory".into());
    }
    try_lock_file(&directory.join(name))
}

/// Desktop saves compare the exact last-opened/saved scene under the same
/// lock used by CLI edits. A conflict never replaces either version.
pub fn save_checked(path: &Path, scene: &Scene, expected: Option<&Scene>) -> Result<(), String> {
    let lock = lock_drawing(path)?;
    let result = (|| {
        if let Some(expected) = expected {
            let actual = load(path).map_err(|e|format!("Drawing changed or disappeared on disk; use Save As to preserve your edits: {e}"))?;
            if &actual != expected {
                return Err("Drawing changed on disk; use Save As to preserve your edits".into());
            }
        }
        save(path, scene)
    })();
    let _ = lock.unlock();
    result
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
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // The actual open is nonblocking even if the directory entry changes
        // after the metadata guard, and a lock alias is never followed.
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let lock = options.open(path).map_err(|e| e.to_string())?;
    // Confirm the actual opened entry is a regular file before locking it.
    if !lock.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Write lock is not a regular file".into());
    }
    lock.try_lock()
        .map_err(|e| format!("Cannot acquire write lock; another writer may be active: {e}"))?;
    Ok(lock)
}

/// Stream exactly one native document; reject legacy text, truncation and trailing data.
fn read_native<T: DeserializeOwned>(path: &Path) -> Result<(T, u32), String> {
    // A named pipe blocks in File::open before a descriptor can be inspected.
    // Reject special paths first, then validate the actual opened descriptor as well.
    if !fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err("Not a regular DrawCraft file".into());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Preserve regular file aliases, but never block on a raced FIFO.
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|e| e.to_string())?;
    let info = file.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() {
        return Err("Not a regular DrawCraft file".into());
    }
    // Do not preallocate a whole file or impose an arbitrary file-size limit.
    read_native_from(BufReader::new(file))
}

/// Validate the same native envelope from files or in-memory clipboard data.
fn read_native_from<T: DeserializeOwned>(mut reader: impl Read) -> Result<(T, u32), String> {
    let mut header = [0; HEADER.len()];
    reader
        .read_exact(&mut header)
        .map_err(|_| "Missing DrawCraft binary header".to_owned())?;
    let (document, frame_version) = if &header == LEGACY_HEADER {
        (
            ciborium::from_reader(&mut reader).map_err(|e| e.to_string())?,
            LEGACY_VERSION,
        )
    } else if &header == HEADER {
        let mut checked = integrity::ChecksumReader::new(&mut reader);
        let document = ciborium::from_reader(&mut checked).map_err(|e| e.to_string())?;
        let computed = checked.checksum();
        let mut footer = [0u8; 4];
        reader
            .read_exact(&mut footer)
            .map_err(|_| "Missing DrawCraft integrity checksum".to_owned())?;
        if u32::from_be_bytes(footer) != computed {
            return Err("DrawCraft integrity checksum mismatch".into());
        }
        (document, VERSION)
    } else {
        return Err("Not a supported DrawCraft binary file".into());
    };
    if reader.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
        return Err("Unexpected trailing drawing data".into());
    }
    Ok((document, frame_version))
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
fn validate_document((document, frame_version): (LoadedDocument, u32)) -> Result<Scene, String> {
    if document.format != FORMAT || document.version != frame_version {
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
        let mut value: ciborium::Value = read_native(&path).unwrap().0;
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
        let mut invalid: ciborium::Value = read_native(&path).unwrap().0;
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

#[cfg(test)]
mod phase_six_bench {
    use super::*;
    use drawcraft_scene::{ImageAsset, Rect, ShapeKind};
    use std::{hint::black_box, time::Instant};
    #[test]
    #[ignore = "opt-in storage size and native save/open benchmark"]
    fn measure_native_image_storage() {
        let mut scene = Scene::default();
        let image = ImageAsset::from_rgba(1920, 1080, vec![255; 1920 * 1080 * 4]).unwrap();
        scene
            .add_image(image, Rect::new(0., 0., 1920., 1080.))
            .unwrap();
        for i in 0..2000 {
            let x = f64::from(i % 80) * 30.;
            let y = f64::from(i / 80) * 20.;
            scene
                .add_text(format!("Label {i}"), Rect::new(x, y, x + 28., y + 18.))
                .unwrap();
        }
        let path = std::env::temp_dir().join(format!(
            "drawcraft-storage-bench-{}.drawcraft",
            std::process::id()
        ));
        let start = Instant::now();
        let bytes = encode(&scene).unwrap();
        let encoded = start.elapsed();
        let start = Instant::now();
        assert_eq!(decode(&bytes).unwrap(), scene);
        let decoded = start.elapsed();
        let start = Instant::now();
        save(&path, &scene).unwrap();
        let saved = start.elapsed();
        let start = Instant::now();
        assert_eq!(load(&path).unwrap(), scene);
        let opened = start.elapsed();
        let size = fs::metadata(&path).unwrap().len();
        assert_eq!(size, bytes.len() as u64);
        fs::remove_file(&path).unwrap();
        println!(
            "native bytes {size}; encode {:.3} ms decode {:.3} ms save {:.3} ms open {:.3} ms",
            encoded.as_secs_f64() * 1000.,
            decoded.as_secs_f64() * 1000.,
            saved.as_secs_f64() * 1000.,
            opened.as_secs_f64() * 1000.
        );
        black_box(bytes);
        // Only the baseline binary writes this tiny v1 fixture when requested.
        if let Some(path) = std::env::var_os("DRAWCRAFT_V1_FIXTURE") {
            let mut fixture = Scene::default();
            let a = fixture
                .add_image(
                    ImageAsset::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 128, 255, 128]).unwrap(),
                    Rect::new(0., 0., 20., 10.),
                )
                .unwrap();
            let b = fixture
                .add_shape(ShapeKind::Circle, Rect::new(30., 0., 50., 20.))
                .unwrap();
            assert!(fixture.group_shapes(&[a.id, b.id]));
            save_new(Path::new(&path), &fixture).unwrap();
        }
    }
}

#[cfg(test)]
mod v2_integrity_tests {
    use super::*;
    use drawcraft_scene::{ImageAsset, Rect, ShapeKind};

    const LEGACY: &[u8] = include_bytes!("../tests/fixtures/legacy-v1.drawcraft");
    #[test]
    fn genuine_v1_image_group_reads_and_v2_round_trip_uses_bytes() {
        assert!(LEGACY.starts_with(LEGACY_HEADER));
        let scene = decode(LEGACY).unwrap();
        assert_eq!(scene.shapes().len(), 2);
        let image = scene.image(scene.shapes()[0].id).unwrap();
        assert_eq!(image.pixels(), &[255, 0, 0, 255, 0, 64, 128, 128]);
        assert_eq!(scene.group_of(scene.shapes()[0].id).unwrap().len(), 2);
        let bytes = encode(&scene).unwrap();
        assert!(bytes.starts_with(HEADER));
        assert_eq!(decode(&bytes).unwrap(), scene);
        // The stored payload is the actual eight original premultiplied bytes;
        // legacy only contains their sixteen ASCII hex digits.
        assert!(
            bytes
                .windows(image.pixels().len())
                .any(|window| window == image.pixels())
        );
        assert!(
            !bytes
                .windows(16)
                .any(|window| window == b"ff0000ff00408080")
        );
        assert!(bytes.len() < LEGACY.len() + 4);
    }

    #[test]
    fn v2_checksum_rejects_valid_looking_pixel_bit_flip_and_bad_footer() {
        let scene = decode(LEGACY).unwrap();
        let bytes = encode(&scene).unwrap();
        let mut bad = bytes.clone();
        let marker = scene.image(scene.shapes()[0].id).unwrap().pixels();
        let index = bad
            .windows(marker.len())
            .position(|window| window == marker)
            .unwrap();
        bad[index + 1] ^= 1;
        assert!(decode(&bad).unwrap_err().contains("checksum mismatch"));
        let mut footer = bytes.clone();
        *footer.last_mut().unwrap() ^= 1;
        assert!(decode(&footer).unwrap_err().contains("checksum mismatch"));
        assert!(decode(&bytes[..bytes.len() - 1]).is_err());
        let mut appended = bytes.clone();
        appended.push(0);
        assert!(decode(&appended).is_err());
        assert_eq!(decode(&bytes).unwrap(), scene);
    }

    #[test]
    fn old_library_envelope_and_new_catalog_are_compatible() {
        // Reuse the exact legacy scene encoded by the old executable.
        let (document, version): (ciborium::Value, u32) = read_native_from(LEGACY).unwrap();
        assert_eq!(version, 1);
        let ciborium::Value::Map(fields) = document else {
            panic!("legacy envelope");
        };
        let scene = fields
            .into_iter()
            .find_map(|(key, value)| (key.as_text() == Some("scene")).then_some(value))
            .unwrap();
        let item = ciborium::Value::Map(vec![
            (
                ciborium::Value::Text("name".into()),
                ciborium::Value::Text("Legacy".into()),
            ),
            (ciborium::Value::Text("scene".into()), scene),
        ]);
        let catalog = ciborium::Value::Map(vec![
            (
                ciborium::Value::Text("format".into()),
                ciborium::Value::Text("drawcraft-library".into()),
            ),
            (
                ciborium::Value::Text("version".into()),
                ciborium::Value::Integer(1.into()),
            ),
            (
                ciborium::Value::Text("items".into()),
                ciborium::Value::Array(vec![item]),
            ),
        ]);
        let dir = std::env::temp_dir().join(format!("drawcraft-v2-library-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("catalog.drawcraft");
        let mut bytes = LEGACY_HEADER.to_vec();
        ciborium::into_writer(&catalog, &mut bytes).unwrap();
        fs::write(&path, &bytes).unwrap();
        let old = library::load(&path).unwrap();
        assert_eq!(old[0].scene, decode(LEGACY).unwrap());
        let updated = library::update(&path, |items| items[0].name = "Updated".into()).unwrap();
        assert!(fs::read(&path).unwrap().starts_with(HEADER));
        assert_eq!(updated, library::load(&path).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cooperating_desktop_cli_save_refuses_stale_baseline_and_lock_contention() {
        let dir =
            std::env::temp_dir().join(format!("drawcraft-v2-conflict-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("doc.drawcraft");
        let original = decode(LEGACY).unwrap();
        save(&path, &original).unwrap();
        let mut external = original.clone();
        external
            .add_text("CLI change".into(), Rect::new(1., 30., 100., 60.))
            .unwrap();
        let mut ours = original.clone();
        ours.add_shape(ShapeKind::Triangle, Rect::new(10., 50., 40., 80.))
            .unwrap();
        let lock = lock_drawing(&path).unwrap();
        assert!(save_checked(&path, &ours, Some(&original)).is_err());
        save(&path, &external).unwrap(); // Simulate a CLI edit holding the shared lock.
        lock.unlock().unwrap();
        assert!(
            save_checked(&path, &ours, Some(&original))
                .unwrap_err()
                .contains("changed on disk")
        );
        assert_eq!(load(&path).unwrap(), external);
        let copy = dir.join("preserved.drawcraft");
        save_checked(&copy, &ours, None).unwrap();
        assert_eq!(load(&copy).unwrap(), ours);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[ignore = "opt-in >512 MiB streaming compatibility and integrity check"]
    fn large_v2_document_has_no_total_size_cap() {
        let asset = ImageAsset::from_rgba(4096, 4096, vec![255; 4096 * 4096 * 4]).unwrap();
        let mut scene = Scene::default();
        for i in 0..10 {
            scene
                .add_image(
                    asset.clone(),
                    Rect::new(f64::from(i) * 100., 0., f64::from(i) * 100. + 64., 64.),
                )
                .unwrap();
        }
        let path = std::env::temp_dir().join(format!(
            "drawcraft-v2-large-{}.drawcraft",
            std::process::id()
        ));
        let start = std::time::Instant::now();
        save_new(&path, &scene).unwrap();
        let saved = start.elapsed();
        let size = fs::metadata(&path).unwrap().len();
        assert!(size > 512 * 1024 * 1024);
        let start = std::time::Instant::now();
        assert_eq!(load(&path).unwrap(), scene);
        let opened = start.elapsed();
        fs::remove_file(&path).unwrap();
        println!(
            "large v2 {} bytes save {:.3}s open {:.3}s",
            size,
            saved.as_secs_f64(),
            opened.as_secs_f64()
        );
    }
    /// Read the user's existing files only when supplied explicitly for the
    /// optional compatibility test; migrate a disposable copy, not originals.
    #[test]
    #[ignore = "opt-in real legacy document and Library compatibility"]
    fn verify_real_legacy_documents_and_library() {
        for name in ["DRAWCRAFT_LEGACY_DOCUMENT", "DRAWCRAFT_LEGACY_SECOND"] {
            if let Some(path) = std::env::var_os(name) {
                let path = Path::new(&path);
                let old = fs::read(path).unwrap();
                let scene = decode(&old).unwrap();
                let new = encode(&scene).unwrap();
                assert_eq!(decode(&new).unwrap(), scene);
                assert_eq!(fs::read(path).unwrap(), old);
                println!(
                    "real drawing {} objects: {} legacy bytes, {} v2 bytes",
                    scene.shapes().len(),
                    old.len(),
                    new.len()
                );
            }
        }
        if let Some(path) = std::env::var_os("DRAWCRAFT_LEGACY_LIBRARY") {
            let path = Path::new(&path);
            let old = fs::read(path).unwrap();
            let items = library::load(path).unwrap();
            let dir = std::env::temp_dir()
                .join(format!("drawcraft-v2-real-library-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            let copy = dir.join("library.drawcraft");
            fs::write(&copy, &old).unwrap();
            let copied = library::update(&copy, |_| {}).unwrap();
            assert_eq!(copied, items);
            assert_eq!(library::load(&copy).unwrap(), items);
            assert_eq!(fs::read(path).unwrap(), old);
            println!(
                "real Library {} items, {} legacy bytes, {} v2 bytes; original unchanged",
                items.len(),
                old.len(),
                fs::metadata(&copy).unwrap().len()
            );
            fs::remove_dir_all(dir).unwrap();
        }
    }
}
