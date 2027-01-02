//! Document modal ownership is explicit; OS close requests and pending saves
//! are separate workflow continuations, not additional competing popups.
use super::document_files::FileAction;

#[derive(Default)]
pub(super) enum ModalState {
    #[default]
    Idle,
    FileMenu,
    Confirm(FileAction),
    Notice {
        message: String,
        // If an asynchronous error arrives during confirmation, do not lose
        // the user's pending action. Resume the confirmation after dismissal.
        resume: Option<FileAction>,
    },
}

impl ModalState {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Idle)
    }
    pub fn dialog_open(&self) -> bool {
        matches!(self, Self::Confirm(_) | Self::Notice { .. })
    }
    pub fn menu_open(&self) -> bool {
        matches!(self, Self::FileMenu)
    }
    pub fn toggle_menu(&mut self) {
        match self {
            Self::Idle => *self = Self::FileMenu,
            Self::FileMenu => *self = Self::Idle,
            _ => {}
        }
    }
    pub fn close_menu(&mut self) {
        if self.menu_open() {
            *self = Self::Idle;
        }
    }
    pub fn confirmation(&self) -> Option<&FileAction> {
        match self {
            Self::Confirm(action) => Some(action),
            _ => None,
        }
    }
    pub fn confirming_close(&self) -> bool {
        matches!(
            self,
            Self::Confirm(FileAction::Close)
                | Self::Notice {
                    resume: Some(FileAction::Close),
                    ..
                }
        )
    }
    pub fn take_confirmation(&mut self) -> Option<FileAction> {
        self.confirmation()?;
        match std::mem::take(self) {
            Self::Confirm(action) => Some(action),
            _ => None,
        }
    }
    pub fn notice(&self) -> Option<&str> {
        match self {
            Self::Notice { message, .. } => Some(message),
            _ => None,
        }
    }
    pub fn show_notice(&mut self, message: String) {
        let resume = match std::mem::take(self) {
            Self::Confirm(action) => Some(action),
            Self::Notice { resume, .. } => resume,
            _ => None,
        };
        *self = Self::Notice { message, resume };
    }
    pub fn dismiss_notice(&mut self) {
        if self.notice().is_none() {
            return;
        }
        if let Self::Notice {
            resume: Some(action),
            ..
        } = std::mem::take(self)
        {
            *self = Self::Confirm(action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_do_not_lose_pending_confirmation_or_open_other_menus() {
        let mut modal = ModalState::Confirm(FileAction::Close);
        modal.toggle_menu();
        assert!(modal.confirming_close());
        modal.show_notice("first error".into());
        modal.show_notice("second error".into());
        assert_eq!(modal.notice(), Some("second error"));
        assert!(modal.confirming_close());
        assert!(modal.take_confirmation().is_none());
        modal.toggle_menu();
        assert!(!modal.menu_open());
        modal.dismiss_notice();
        assert!(matches!(modal.take_confirmation(), Some(FileAction::Close)));
        assert!(!modal.is_open());
        modal.toggle_menu();
        modal.show_notice("error".into());
        assert!(modal.dialog_open());
        modal.dismiss_notice();
        assert!(!modal.is_open());
    }
}
