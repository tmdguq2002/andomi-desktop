//! Driver positions are HWP offsets, never UTF-8 byte offsets.
use serde::Serialize;
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HwpState {
    NotInstalled,
    NotRunning,
    Connected,
    Busy,
    Readonly,
}
#[derive(Clone, Debug)]
pub struct HwpStatus {
    pub hwp: HwpState,
    pub version: Option<String>,
    pub security_module: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HwpError {
    NotInstalled,
    NotRunning,
    Busy,
    Readonly,
    Unresponsive,
    Failed,
    SecurityDenied,
    UnsupportedSelection,
    TooLarge,
}
impl HwpError {
    pub fn code(self) -> &'static str {
        match self {
            Self::NotInstalled => "hwp_not_installed",
            Self::NotRunning => "hwp_not_running",
            Self::Busy => "hwp_busy",
            Self::Readonly => "hwp_readonly",
            Self::Unresponsive => "hwp_unresponsive",
            Self::Failed => "hwp_failed",
            Self::SecurityDenied => "security_denied",
            Self::UnsupportedSelection => "unsupported_selection",
            Self::TooLarge => "too_large",
        }
    }
}
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ListPos {
    pub list: i32,
    pub para: i32,
    pub pos: i32,
}
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParaRef {
    pub list: i32,
    pub para: i32,
}
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Range {
    pub start: ListPos,
    pub end: ListPos,
}
/// A collapsed range indicates a caret. Reject object selections in the driver.
#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    pub range: Range,
    pub doc_key: u64,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub enum ReadBlock {
    Paragraph(String),
    Table(Vec<Vec<String>>),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SizeHu {
    pub width: i32,
    pub height: i32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LogoAsset {
    Organization,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Int(i32),
    Bool(bool),
    Text(String),
}
pub fn allowed_run(action: &str) -> bool {
    matches!(
        action,
        "MoveDocBegin"
            | "MoveDocEnd"
            | "MoveParaBegin"
            | "MoveSelParaEnd"
            | "Delete"
            | "BreakPara"
            | "BreakPage"
            | "BreakSection"
            | "TableRightCell"
            | "Close"
            | "ParagraphShapeAlignCenter"
            | "ParagraphShapeAlignLeft"
            | "ParagraphShapeAlignRight"
            | "ParagraphShapeAlignJustify"
            | "TableCellBlock"
            | "TableCellBlockExtend"
            | "TableMergeCell"
            | "Cancel"
    )
}
pub fn allowed_execute(action: &str, items: &[(&str, Value)]) -> bool {
    !items.is_empty()
        && items.iter().all(|(key, value)| {
            matches!(
                (action, *key, value),
                (
                    "ParagraphShape",
                    "LeftMargin"
                        | "Indentation"
                        | "PrevSpacing"
                        | "NextSpacing"
                        | "LineSpacingType"
                        | "LineSpacing",
                    Value::Int(_)
                ) | ("CharShape", "Height", Value::Int(_))
                    | (
                        "CharShape",
                        "FaceNameHangul" | "FaceNameLatin",
                        Value::Text(_)
                    )
                    | ("CharShape", "Bold", Value::Bool(_))
                    | ("InsertText", "Text", Value::Text(_))
                    | ("TableCreate", "Rows" | "Cols" | "WidthType", Value::Int(_))
            )
        })
}
pub trait HwpDriver {
    fn supports_merge(&self) -> bool {
        false
    }
    fn status(&mut self) -> Result<HwpStatus, HwpError>; // 설치, 연결, 편집 가능, 버전
    fn selection(&mut self) -> Result<Selection, HwpError>; // 목록 ID, 시작·끝 문단과 위치. 블록이 없으면 캐럿 문단
    fn paragraph_text(&mut self, at: ParaRef) -> Result<String, HwpError>;
    fn select(&mut self, range: Range) -> Result<(), HwpError>;
    fn run(&mut self, action: &'static str) -> Result<(), HwpError>; // 허용 목록의 액션 ID만
    fn execute(
        &mut self,
        action: &'static str,
        items: &[(&'static str, Value)],
    ) -> Result<(), HwpError>;
    fn insert_text(&mut self, text: &str) -> Result<(), HwpError>;
    fn insert_picture(&mut self, asset: LogoAsset, size: SizeHu) -> Result<(), HwpError>;
    fn read_range(&mut self, range: Range) -> Result<Vec<ReadBlock>, HwpError>; // 문단 텍스트와 표 셀 구조
}
