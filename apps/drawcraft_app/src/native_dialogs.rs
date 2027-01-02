//! Native dialog builders capture the current window on the UI thread.
//! The existing busy guards keep it alive while a chooser or write runs.
#[derive(Clone, Default)]
pub(super) struct NativeDialogs {
    pub file: rfd::FileDialog,
    pub message: rfd::MessageDialog,
}
impl NativeDialogs {
    pub fn parented(frame: &eframe::Frame) -> Self {
        Self {
            file: rfd::FileDialog::new().set_parent(frame),
            message: rfd::MessageDialog::new().set_parent(frame),
        }
    }
}
