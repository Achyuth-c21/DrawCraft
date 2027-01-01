//! Native Linux file-manager intake. Document paths arrive as command-line arguments.
use eframe::egui;
use std::{
    collections::VecDeque,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// OS requests belong to the desktop adapter, not to saved scene data.
#[derive(Default)]
pub(super) struct OpenRequests {
    files: VecDeque<PathBuf>,
}

impl OpenRequests {
    /// Only the app's own document extension is accepted, without lossy conversion of names.
    pub(super) fn from_args(args: impl IntoIterator<Item = OsString>) -> Self {
        let mut requests = Self::default();
        requests.add(args.into_iter().map(PathBuf::from));
        requests
    }

    fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.files.extend(paths.into_iter().filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("drawcraft"))
        }));
    }

    /// Return one queued path per frame so multi-file launches can open separate windows.
    pub(super) fn take(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
        let next = self.files.pop_front();
        if !self.files.is_empty() {
            ctx.request_repaint();
        }
        next
    }
}

/// One drawing per window: launch the same executable with the real Path, not a shell string.
pub(super) fn new_window(path: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = std::process::Command::new(exe)
        .arg(path)
        .spawn()
        .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    reap_child(child);
    Ok(())
}

/// Dropping Child does not reap an exited process on Unix. Wait off the UI
/// thread so closing a second window never leaves a zombie or blocks drawing.
/// Return the wait result through its join handle for lifecycle verification.
fn reap_child(
    mut child: std::process::Child,
) -> std::thread::JoinHandle<std::io::Result<std::process::ExitStatus>> {
    std::thread::spawn(move || child.wait())
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The same background wait used by a new window reaps a real Linux
    /// child process and returns its exit status without opening another UI.
    #[cfg(target_os = "linux")]
    #[test]
    fn background_wait_reaps_exited_child() {
        let child = std::process::Command::new("/bin/sh")
            .args(["-c", "exit 7"])
            .spawn()
            .unwrap();
        let status = reap_child(child).join().unwrap().unwrap();
        assert_eq!(status.code(), Some(7));
    }

    #[test]
    fn queued_paths_keep_native_names_and_ignore_other_types() {
        let ctx = egui::Context::default();
        let mut requests = OpenRequests::from_args(
            [
                "--unrecognized-option",
                "Circuit γ.drawcraft",
                "drawing.json",
                "Wide name.DRAWCRAFT",
            ]
            .map(OsString::from),
        );
        assert_eq!(
            requests.take(&ctx),
            Some(PathBuf::from("Circuit γ.drawcraft"))
        );
        assert_eq!(
            requests.take(&ctx),
            Some(PathBuf::from("Wide name.DRAWCRAFT"))
        );
        assert_eq!(requests.take(&ctx), None);
    }
}
