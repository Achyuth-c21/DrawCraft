//! Native dialog builders capture the current window on the UI thread.
//! The existing busy guards keep it alive while a chooser or write runs.
#[derive(Clone, Default)]
pub(super) struct NativeDialogs {
    pub file: rfd::FileDialog,
}
impl NativeDialogs {
    pub fn parented(frame: &eframe::Frame) -> Self {
        Self {
            file: rfd::FileDialog::new().set_parent(frame),
        }
    }
}

/// The native chooser only confirms the selected filename, not a different
/// path after extension normalization. Ask inside the parent window instead
/// of using rfd's Linux message backend, which ignores its parent handle.
pub(super) fn needs_replace_confirmation(
    chosen: &std::path::Path,
    target: &std::path::Path,
) -> bool {
    chosen != target && target.exists()
}
