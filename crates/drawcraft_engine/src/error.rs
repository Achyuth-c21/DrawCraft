//! Typed command errors. Frontends decide how to present them; the engine
//! distinguishes invalid input, missing records, workflow conflicts and
//! rejected/no-op commands without parsing display strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    UnknownObject,
    InvalidInput(&'static str),
    Conflict(&'static str),
    Rejected(&'static str),
    Busy,
    InvalidDocument(String),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownObject => f.write_str("Unknown object ID"),
            Self::InvalidInput(message) | Self::Conflict(message) | Self::Rejected(message) => {
                f.write_str(message)
            }
            Self::Busy => f.write_str("Finish the active document gesture before starting a batch"),
            Self::InvalidDocument(message) => write!(f, "Invalid document: {message}"),
        }
    }
}
impl std::error::Error for EngineError {}
// Existing CLI diagnostics are text; conversion occurs at its boundary.
impl From<EngineError> for String {
    fn from(error: EngineError) -> Self {
        error.to_string()
    }
}
