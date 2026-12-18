use crate::HwpError;
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum DocError {
    Hwp(HwpError),
    InvalidInput,
    NoSelection,
    TooLarge,
    InvalidMarkdown,
    RevertUnavailable,
    PreviewExpired,
    Cancelled,
    InvalidResponse,
}
impl From<HwpError> for DocError {
    fn from(err: HwpError) -> Self {
        Self::Hwp(err)
    }
}
impl DocError {
    pub fn code(self) -> &'static str {
        match self {
            Self::Hwp(err) => err.code(),
            Self::InvalidInput => "invalid_input",
            Self::NoSelection => "no_selection",
            Self::TooLarge => "too_large",
            Self::InvalidMarkdown => "invalid_markdown",
            Self::RevertUnavailable => "revert_unavailable",
            Self::PreviewExpired => "preview_expired",
            Self::Cancelled => "cancelled",
            Self::InvalidResponse => "invalid_response",
        }
    }
}
