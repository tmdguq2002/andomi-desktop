//! Output naming rules (architecture.md §5.6).
//!
//! Pure string functions over Windows paths. They behave the same on every host OS and never
//! touch the file system; the caller passes in what already exists.
//!
//! A `suffix` argument is the user's override (`settings.helpers.<id>.suffix` or
//! `OutputPolicy.suffix`). `None` applies the table in §5.6. An override replaces everything the
//! table puts between the stem and the extension. For PDF splitting, `{range}` in the override
//! is replaced by the page label, as in the §7.1 manifest example.

use std::fmt;
use std::num::NonZeroUsize;

use unicode_normalization::UnicodeNormalization;

use crate::page_range::PageRange;
use crate::{ErrorCode, JobError, JobId, OnConflict};

/// Windows `MAX_PATH`. It counts the terminating NUL, so a plain path has at most 259 units.
const MAX_PATH: usize = 260;
/// Longest file or folder name, in UTF-16 units. The `\\?\` prefix does not lift this limit.
const MAX_COMPONENT: usize = 255;
/// Longest extended-length path, in UTF-16 units and including the NUL.
const MAX_EXTENDED_PATH: usize = 32_767;
/// Highest number tried for `name (N).ext`.
const MAX_CONFLICT_NUMBER: u32 = 9_999;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamingError {
    /// The suffix contains a character that Windows does not allow in file names.
    InvalidSuffix,
    /// Not an absolute drive or UNC path, or it contains `.`/`..`/empty components.
    InvalidPath,
    /// Too long even with the `\\?\` prefix.
    PathTooLong,
    /// `onConflict` is `fail` and the file exists, or no free number is left.
    AlreadyExists,
}

impl fmt::Display for NamingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidSuffix => "파일 이름 뒤에 붙일 글자에 쓸 수 없는 문자가 있어요",
            Self::InvalidPath => "저장할 폴더 위치를 알 수 없어요",
            Self::PathTooLong => "저장할 파일의 경로가 너무 길어요",
            Self::AlreadyExists => "같은 이름의 파일이 이미 있어요",
        })
    }
}

impl std::error::Error for NamingError {}

impl From<NamingError> for JobError {
    fn from(error: NamingError) -> Self {
        JobError {
            code: match error {
                NamingError::InvalidSuffix | NamingError::InvalidPath => ErrorCode::OptionInvalid,
                NamingError::PathTooLong => ErrorCode::OutputPathTooLong,
                NamingError::AlreadyExists => ErrorCode::OutputExists,
            },
            message: error.to_string(),
            hint: (error == NamingError::AlreadyExists)
                .then(|| "기존 파일의 이름을 바꾸거나 옮긴 뒤 다시 해 주세요".to_owned()),
            detail: None,
            retryable: false,
            input_path: None,
        }
    }
}

/// Wanted output file name before conflict resolution: NFC, and always valid on Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputName {
    stem: String,
    /// With the leading dot, or empty.
    ext: String,
    /// Stem tried after the first conflict, before numbering starts.
    fallback_stem: Option<String>,
}

impl OutputName {
    fn new(stem: &str, suffix: &str, ext: &str) -> Self {
        let stem: String = stem
            .chars()
            .map(replace_forbidden)
            .chain(suffix.chars())
            .nfc()
            .collect();
        let ext: String = ext.chars().map(replace_forbidden).nfc().collect();
        // Windows silently drops dots and spaces at the end of a name.
        let trailing = ['.', ' '];
        let ext = ext.trim_end_matches(trailing).to_owned();
        let stem = if ext.is_empty() {
            stem.trim_end_matches(trailing).to_owned()
        } else {
            stem
        };
        // "CON.pdf" is the console device, whatever the extension.
        let stem = if is_reserved_name(&format!("{stem}{ext}")) {
            format!("_{stem}")
        } else {
            stem
        };
        Self {
            stem,
            ext,
            fallback_stem: None,
        }
    }

    /// File name if nothing conflicts.
    pub fn file_name(&self) -> String {
        format!("{}{}", self.stem, self.ext)
    }

    /// `name.ext`, (fallback), `name (2).ext`, `name (3).ext`, ...
    fn candidates(&self) -> impl Iterator<Item = String> + '_ {
        let numbered = self.fallback_stem.as_ref().unwrap_or(&self.stem);
        std::iter::once(self.file_name())
            .chain(
                self.fallback_stem
                    .iter()
                    .map(|stem| format!("{stem}{}", self.ext)),
            )
            .chain((2..=MAX_CONFLICT_NUMBER).map(move |n| format!("{numbered} ({n}){}", self.ext)))
    }
}

/// `<stem>_누끼.png`
pub fn bg_remove(input: &str, suffix: Option<&str>) -> Result<OutputName, NamingError> {
    named(input, suffix, "_누끼", ".png")
}

/// `<first stem>_외<N-1>건_합본.pdf`. `others` is the number of inputs after the first.
pub fn pdf_merge(
    first_input: &str,
    others: NonZeroUsize,
    suffix: Option<&str>,
) -> Result<OutputName, NamingError> {
    named(first_input, suffix, &format!("_외{others}건_합본"), ".pdf")
}

/// `<stem>_p<start>-<end>.pdf`, or `<stem>_p<page>.pdf` for a single page.
pub fn pdf_split_range(
    input: &str,
    range: PageRange,
    suffix: Option<&str>,
) -> Result<OutputName, NamingError> {
    let label = range.to_string();
    let suffix = suffix.map(|suffix| suffix.replace("{range}", &label));
    named(input, suffix.as_deref(), &format!("_p{label}"), ".pdf")
}

/// `<stem>_<page>.pdf`, zero-padded to the width of `total_pages` and at least two digits.
pub fn pdf_split_page(
    input: &str,
    page: u32,
    total_pages: u32,
    suffix: Option<&str>,
) -> Result<OutputName, NamingError> {
    let width = total_pages.to_string().len().max(2);
    let label = format!("{page:0width$}");
    let suffix = suffix.map(|suffix| suffix.replace("{range}", &label));
    named(input, suffix.as_deref(), &format!("_{label}"), ".pdf")
}

/// `<stem>_블러.<original extension>`
pub fn face_blur(input: &str, suffix: Option<&str>) -> Result<OutputName, NamingError> {
    named(input, suffix, "_블러", split_name(file_name(input)).1)
}

/// `<stem>.pdf`, then `<stem>_변환.pdf` on conflict, then `<stem>_변환 (2).pdf`.
pub fn hwp_to_pdf(input: &str, suffix: Option<&str>) -> Result<OutputName, NamingError> {
    let mut name = named(input, suffix, "", ".pdf")?;
    if suffix.is_none() {
        name.fallback_stem = Some(named(input, None, "_변환", ".pdf")?.stem);
    }
    Ok(name)
}

/// `<stem>_x<scale>.<original extension>`
pub fn upscale(input: &str, scale: u32, suffix: Option<&str>) -> Result<OutputName, NamingError> {
    let default = format!("_x{scale}");
    named(input, suffix, &default, split_name(file_name(input)).1)
}

fn named(
    input: &str,
    suffix: Option<&str>,
    default_suffix: &str,
    ext: &str,
) -> Result<OutputName, NamingError> {
    if suffix.is_some_and(|suffix| suffix.chars().any(is_forbidden)) {
        return Err(NamingError::InvalidSuffix);
    }
    let (stem, _) = split_name(file_name(input));
    if stem.is_empty() {
        return Err(NamingError::InvalidPath);
    }
    Ok(OutputName::new(stem, suffix.unwrap_or(default_suffix), ext))
}

/// Name of the n-th temporary file of a job, next to the final output (§5.5).
pub fn temp_file_name(job_id: &JobId, n: u32) -> String {
    format!(".~andomi-{job_id}-{n}.tmp")
}

/// Chooses the final path in `dir`.
///
/// `is_taken` receives a full path and reports whether it exists. `protected` lists the inputs
/// of the job and the outputs it has already produced. Those are never chosen, not even with
/// `Overwrite`: that case falls back to renaming. Otherwise `a.jpg` and `a.png` in one batch
/// would both end up in `a_누끼.png`.
///
/// The result is meant for display and for the API. Pass it through [`to_fs_path`] before any
/// file system call.
pub fn resolve_output_path(
    dir: &str,
    name: &OutputName,
    on_conflict: OnConflict,
    protected: &[String],
    is_taken: impl Fn(&str) -> bool,
) -> Result<String, NamingError> {
    let protected_keys: Vec<String> = protected.iter().map(|path| path_key(path)).collect();
    let is_protected = |path: &str| protected_keys.contains(&path_key(path));

    let wanted = join(dir, &name.file_name());
    // Checked first, so that an over-long name is reported as such and not as a conflict.
    to_fs_path(&wanted)?;
    match on_conflict {
        OnConflict::Overwrite if !is_protected(&wanted) => return Ok(wanted),
        OnConflict::Fail if is_protected(&wanted) || is_taken(&wanted) => {
            return Err(NamingError::AlreadyExists)
        }
        OnConflict::Fail => return Ok(wanted),
        OnConflict::Overwrite | OnConflict::Rename => {}
    }
    let path = name
        .candidates()
        .map(|candidate| join(dir, &candidate))
        .find(|path| !is_protected(path) && !is_taken(path))
        .ok_or(NamingError::AlreadyExists)?;
    to_fs_path(&path)?;
    Ok(path)
}

/// Converts an absolute path for file system calls: paths that exceed `MAX_PATH` get the
/// `\\?\` (or `\\?\UNC\`) prefix, shorter ones are returned unchanged.
pub fn to_fs_path(path: &str) -> Result<String, NamingError> {
    let backslashed;
    let (prefix, rest) = if let Some(rest) = strip_prefix_ignore_case(path, r"\\?\UNC\") {
        (r"\\?\UNC\", rest)
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        (r"\\?\", rest)
    } else {
        backslashed = path.replace('/', r"\");
        match backslashed.strip_prefix(r"\\") {
            Some(rest) => (r"\\?\UNC\", rest),
            None => (r"\\?\", backslashed.as_str()),
        }
    };

    let is_unc = prefix.ends_with(r"UNC\");
    // A single trailing separator is fine ("C:\").
    let components: Vec<&str> = rest
        .strip_suffix('\\')
        .unwrap_or(rest)
        .split('\\')
        .collect();
    let drive = components[0].as_bytes();
    let has_root = if is_unc {
        components.len() >= 2 && components[0] != "?"
    } else {
        drive.len() == 2 && drive[0].is_ascii_alphabetic() && drive[1] == b':' && rest.len() > 2
    };
    if !has_root || components.iter().any(|c| matches!(*c, "" | "." | "..")) {
        return Err(NamingError::InvalidPath);
    }

    let extended = format!("{prefix}{rest}");
    if components.iter().any(|c| utf16_len(c) > MAX_COMPONENT)
        || utf16_len(&extended) >= MAX_EXTENDED_PATH
    {
        return Err(NamingError::PathTooLong);
    }
    if utf16_len(path) >= MAX_PATH {
        Ok(extended)
    } else {
        Ok(path.to_owned())
    }
}

/// Key for comparing paths: ignores case, `/` vs `\`, the `\\?\` prefix and NFC vs NFD.
///
/// NTFS itself treats NFC and NFD names as different files although they look identical, so
/// callers that keep a set of used names should store this key.
pub fn path_key(path: &str) -> String {
    let path = path.replace('/', r"\");
    let path = if let Some(rest) = strip_prefix_ignore_case(&path, r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(&path).to_owned()
    };
    path.nfc()
        .collect::<String>()
        .to_lowercase()
        .nfc()
        .collect()
}

/// Last component of a Windows path.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Folder of a Windows file path. Drive roots keep their separator (`C:\`).
pub fn parent_dir(path: &str) -> &str {
    let dir = path[..path.len() - file_name(path).len()].trim_end_matches(['\\', '/']);
    if dir.ends_with(':') {
        &path[..dir.len() + 1]
    } else {
        dir
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with(['\\', '/']) {
        format!("{dir}{name}")
    } else {
        format!(r"{dir}\{name}")
    }
}

/// Splits at the last dot; the extension keeps its dot and its case.
fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < name.len() => name.split_at(dot),
        _ => (name, ""),
    }
}

fn is_forbidden(c: char) -> bool {
    c < ' ' || r#"<>:"/\|?*"#.contains(c)
}

fn replace_forbidden(c: char) -> char {
    if is_forbidden(c) {
        '_'
    } else {
        c
    }
}

/// DOS device names. Windows looks only at the part before the first dot.
fn is_reserved_name(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let number = base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"));
    let mut chars = number.unwrap_or("").chars();
    matches!(
        (chars.next(), chars.next()),
        (Some('1'..='9' | '¹' | '²' | '³'), None)
    )
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(result: Result<OutputName, NamingError>) -> String {
        result.unwrap().file_name()
    }

    fn others(n: usize) -> NonZeroUsize {
        NonZeroUsize::new(n).unwrap()
    }

    fn range(start: u32, end: u32) -> PageRange {
        PageRange::new(start, end).unwrap()
    }

    /// Resolves in `C:\문서` with rename, against a list of existing file names.
    fn rename(output: OutputName, existing: &[&str]) -> String {
        let taken: Vec<String> = existing
            .iter()
            .map(|n| path_key(&join(r"C:\문서", n)))
            .collect();
        resolve_output_path(r"C:\문서", &output, OnConflict::Rename, &[], |path| {
            taken.contains(&path_key(path))
        })
        .unwrap()
    }

    #[test]
    fn table_examples() {
        assert_eq!(
            name(bg_remove(r"C:\a\증명사진.jpg", None)),
            "증명사진_누끼.png"
        );
        assert_eq!(
            name(pdf_merge(r"C:\a\1월보고.pdf", others(2), None)),
            "1월보고_외2건_합본.pdf"
        );
        let report = r"C:\a\보고서.pdf";
        assert_eq!(
            name(pdf_split_range(report, range(1, 3), None)),
            "보고서_p1-3.pdf"
        );
        assert_eq!(
            name(pdf_split_range(report, range(5, 5), None)),
            "보고서_p5.pdf"
        );
        assert_eq!(name(pdf_split_page(report, 1, 12, None)), "보고서_01.pdf");
        assert_eq!(name(face_blur(r"C:\a\아이들.jpg", None)), "아이들_블러.jpg");
        assert_eq!(name(hwp_to_pdf(r"C:\a\공문.hwp", None)), "공문.pdf");
        assert_eq!(name(upscale(r"C:\a\사진.png", 2, None)), "사진_x2.png");
    }

    #[test]
    fn page_number_padding() {
        let page = |page, total| name(pdf_split_page(r"C:\가.pdf", page, total, None));
        assert_eq!(page(1, 9), "가_01.pdf");
        assert_eq!(page(99, 99), "가_99.pdf");
        assert_eq!(page(7, 100), "가_007.pdf");
        assert_eq!(page(1000, 1000), "가_1000.pdf");
    }

    #[test]
    fn stems_and_extensions() {
        assert_eq!(
            name(bg_remove(r"C:\a.b\사진.최종.JPG", None)),
            "사진.최종_누끼.png"
        );
        assert_eq!(name(face_blur(r"C:\IMG_1.JPG", None)), "IMG_1_블러.JPG");
        assert_eq!(name(face_blur(r"C:\a.b\사진", None)), "사진_블러");
        assert_eq!(name(bg_remove(r"C:\.hidden", None)), ".hidden_누끼.png");
        assert_eq!(name(bg_remove("C:/a/사진.jpg", None)), "사진_누끼.png");
    }

    #[test]
    fn custom_suffix() {
        assert_eq!(name(bg_remove(r"C:\가.jpg", Some("-투명"))), "가-투명.png");
        assert_eq!(
            name(pdf_merge(r"C:\가.pdf", others(1), Some("_묶음"))),
            "가_묶음.pdf"
        );
        let split = |s| name(pdf_split_range(r"C:\가.pdf", range(1, 3), Some(s)));
        assert_eq!(split("_p{range}"), "가_p1-3.pdf");
        assert_eq!(split(" {range}쪽"), "가 1-3쪽.pdf");
        assert_eq!(split("_조각"), "가_조각.pdf");
        assert_eq!(
            name(pdf_split_page(r"C:\가.pdf", 2, 12, Some("-{range}"))),
            "가-02.pdf"
        );
    }

    #[test]
    fn suffix_with_forbidden_characters_is_rejected() {
        for suffix in [
            r"\..\x", "/x", ":s", "*", "?", "\"", "<", ">", "|", "\n", "\0",
        ] {
            assert_eq!(
                bg_remove(r"C:\가.jpg", Some(suffix)),
                Err(NamingError::InvalidSuffix),
                "{suffix:?}"
            );
        }
    }

    #[test]
    fn forbidden_characters_in_the_stem_are_replaced() {
        assert_eq!(
            name(bg_remove("C:\\a<b>:\"|?*\u{1}.jpg", None)),
            "a_b________누끼.png"
        );
    }

    #[test]
    fn reserved_names() {
        for device in ["CON", "prn", "Aux", "NUL", "COM1", "lpt9", "COM¹", "CONIN$"] {
            let input = format!(r"\\?\C:\{device}.hwp");
            assert_eq!(name(hwp_to_pdf(&input, None)), format!("_{device}.pdf"));
            // With a suffix the name is no longer reserved.
            assert_eq!(name(bg_remove(&input, None)), format!("{device}_누끼.png"));
        }
        assert_eq!(name(hwp_to_pdf(r"C:\con.최종.hwp", None)), "_con.최종.pdf");
        assert_eq!(name(hwp_to_pdf(r"C:\NUL .hwp", None)), "_NUL .pdf");
        for normal in ["CONSOLE", "COM0", "COM10", "COM", "LPT", "콘"] {
            let input = format!(r"C:\{normal}.hwp");
            assert_eq!(name(hwp_to_pdf(&input, None)), format!("{normal}.pdf"));
        }
    }

    #[test]
    fn conflicts_are_numbered_from_two() {
        let output = || bg_remove(r"C:\문서\사진.jpg", None).unwrap();
        assert_eq!(rename(output(), &[]), r"C:\문서\사진_누끼.png");
        assert_eq!(
            rename(output(), &["사진_누끼.png"]),
            r"C:\문서\사진_누끼 (2).png"
        );
        assert_eq!(
            rename(output(), &["사진_누끼.png", "사진_누끼 (2).png"]),
            r"C:\문서\사진_누끼 (3).png"
        );
        assert_eq!(
            rename(output(), &["사진_누끼.png", "사진_누끼 (3).png"]),
            r"C:\문서\사진_누끼 (2).png"
        );
        // Windows file names are case-insensitive.
        let latin = bg_remove(r"C:\문서\Photo.jpg", Some("_cut")).unwrap();
        assert_eq!(
            rename(latin, &["PHOTO_CUT.PNG"]),
            r"C:\문서\Photo_cut (2).png"
        );
    }

    #[test]
    fn hwp_conflict_uses_the_converted_name_first() {
        let output = || hwp_to_pdf(r"C:\문서\공문.hwp", None).unwrap();
        assert_eq!(rename(output(), &["공문.pdf"]), r"C:\문서\공문_변환.pdf");
        assert_eq!(
            rename(output(), &["공문.pdf", "공문_변환.pdf"]),
            r"C:\문서\공문_변환 (2).pdf"
        );
        let custom = hwp_to_pdf(r"C:\문서\공문.hwp", Some("_PDF")).unwrap();
        assert_eq!(
            rename(custom, &["공문_PDF.pdf"]),
            r"C:\문서\공문_PDF (2).pdf"
        );
    }

    #[test]
    fn overwrite_and_fail_policies() {
        let output = face_blur(r"C:\a\사진.jpg", None).unwrap();
        let resolve = |policy, taken: bool| {
            resolve_output_path(r"C:\a", &output, policy, &[], move |_| taken)
        };
        let wanted = r"C:\a\사진_블러.jpg".to_owned();
        assert_eq!(resolve(OnConflict::Overwrite, true), Ok(wanted.clone()));
        assert_eq!(resolve(OnConflict::Fail, false), Ok(wanted));
        assert_eq!(
            resolve(OnConflict::Fail, true),
            Err(NamingError::AlreadyExists)
        );
        assert_eq!(
            resolve(OnConflict::Rename, true),
            Err(NamingError::AlreadyExists)
        );
    }

    #[test]
    fn inputs_are_never_overwritten() {
        let inputs = [r"\\?\c:\A\사진.JPG".to_owned()];
        let output = face_blur(r"C:\a\사진.jpg", Some("")).unwrap();
        let resolve = |policy| resolve_output_path(r"C:\a", &output, policy, &inputs, |_| false);
        assert_eq!(
            resolve(OnConflict::Overwrite).unwrap(),
            r"C:\a\사진 (2).jpg"
        );
        assert_eq!(resolve(OnConflict::Rename).unwrap(), r"C:\a\사진 (2).jpg");
        assert_eq!(resolve(OnConflict::Fail), Err(NamingError::AlreadyExists));
    }

    #[test]
    fn outputs_of_the_same_job_are_not_overwritten() {
        let first = r"C:\a\사진_누끼.png".to_owned();
        let output = bg_remove(r"C:\a\사진.png", None).unwrap();
        let path =
            resolve_output_path(r"C:\a", &output, OnConflict::Overwrite, &[first], |_| false);
        assert_eq!(path.unwrap(), r"C:\a\사진_누끼 (2).png");
    }

    #[test]
    fn existing_output_maps_to_output_exists() {
        let error = JobError::from(NamingError::AlreadyExists);
        assert_eq!(error.code, ErrorCode::OutputExists);
        assert!(!error.retryable);
        assert_eq!(error.message, "같은 이름의 파일이 이미 있어요");
        assert_eq!(
            error.hint.as_deref(),
            Some("기존 파일의 이름을 바꾸거나 옮긴 뒤 다시 해 주세요")
        );
    }

    #[test]
    fn trailing_dots_and_spaces() {
        assert_eq!(name(face_blur(r"C:\사진", Some("_x. "))), "사진_x");
        assert_eq!(name(face_blur("C:\\사진.jpg ", None)), "사진_블러.jpg");
        assert_eq!(bg_remove(r"C:\a\", None), Err(NamingError::InvalidPath));
    }

    #[test]
    fn korean_nfc_and_nfd() {
        let nfc = "증명사진";
        let nfd: String = nfc.nfd().collect();
        assert_ne!(nfc, nfd);
        let from_nfd = bg_remove(&format!(r"C:\문서\{nfd}.jpg"), None).unwrap();
        assert_eq!(from_nfd.file_name(), "증명사진_누끼.png");
        // An existing NFD name looks the same to the user, so it counts as a conflict.
        assert_eq!(
            rename(from_nfd, &[&format!("{nfd}_누끼.png")]),
            r"C:\문서\증명사진_누끼 (2).png"
        );
        // A decomposed suffix is normalized as well.
        let suffix: String = "_누끼".nfd().collect();
        assert_eq!(name(bg_remove(r"C:\가.jpg", Some(&suffix))), "가_누끼.png");
        // The folder is existing data and must stay byte-identical.
        let dir = format!(r"C:\{nfd}");
        let output = bg_remove(r"C:\가.jpg", None).unwrap();
        let path = resolve_output_path(&dir, &output, OnConflict::Rename, &[], |_| false);
        assert_eq!(path.unwrap(), format!(r"{dir}\가_누끼.png"));
    }

    #[test]
    fn unc_paths() {
        let input = r"\\server\공유\부서\보고.pdf";
        assert_eq!(file_name(input), "보고.pdf");
        assert_eq!(parent_dir(input), r"\\server\공유\부서");
        assert_eq!(parent_dir(r"\\server\공유\보고.pdf"), r"\\server\공유");
        let output = pdf_merge(input, others(1), None).unwrap();
        let resolve = |dir| resolve_output_path(dir, &output, OnConflict::Rename, &[], |_| false);
        assert_eq!(
            resolve(parent_dir(input)).unwrap(),
            r"\\server\공유\부서\보고_외1건_합본.pdf"
        );
    }

    #[test]
    fn parent_of_drive_root() {
        assert_eq!(parent_dir(r"C:\a.pdf"), r"C:\");
        assert_eq!(parent_dir(r"C:\a\b.pdf"), r"C:\a");
        assert_eq!(join(parent_dir(r"C:\a.pdf"), "b.pdf"), r"C:\b.pdf");
    }

    /// `C:\` + 200-character folders + a file name, `len` characters in total.
    fn path_of_len(root: &str, len: usize) -> String {
        let mut path = root.to_owned();
        while len - path.chars().count() > 201 {
            path.push_str(&"가".repeat(100));
            path.push('\\');
        }
        let rest = len - path.chars().count();
        path.push_str(&"나".repeat(rest));
        assert_eq!(path.chars().count(), len);
        path
    }

    #[test]
    fn long_paths_get_the_extended_prefix() {
        let longest_plain = path_of_len(r"C:\", 259);
        assert_eq!(to_fs_path(&longest_plain), Ok(longest_plain.clone()));
        for len in [260, 261, 1000] {
            let long = path_of_len(r"C:\", len);
            assert_eq!(to_fs_path(&long), Ok(format!(r"\\?\{long}")), "{len}");
        }
        let unc = path_of_len(r"\\server\공유\", 300);
        let extended = format!(r"\\?\UNC\{}", &unc[2..]);
        assert_eq!(to_fs_path(&unc), Ok(extended.clone()));
        // Already converted: unchanged.
        assert_eq!(to_fs_path(&extended), Ok(extended));
        // `\\?\` disables separator conversion in Windows, so it happens here.
        let slashed = path_of_len(r"C:\", 300).replace('\\', "/");
        let fixed = to_fs_path(&slashed).unwrap();
        assert!(fixed.starts_with(r"\\?\C:\") && !fixed.contains('/'));
    }

    #[test]
    fn length_is_counted_in_utf16_units() {
        // 130 emoji are 260 UTF-16 units: too long for one name.
        let path = format!(r"C:\{}", "😀".repeat(130));
        assert_eq!(to_fs_path(&path), Err(NamingError::PathTooLong));
        assert!(to_fs_path(&format!(r"C:\{}", "😀".repeat(127))).is_ok());
    }

    #[test]
    fn too_long_even_with_the_prefix() {
        let name_255 = format!(r"C:\{}", "가".repeat(255));
        assert!(to_fs_path(&name_255).is_ok());
        assert_eq!(
            to_fs_path(&format!(r"C:\{}", "가".repeat(256))),
            Err(NamingError::PathTooLong)
        );
        assert_eq!(
            to_fs_path(&path_of_len(r"C:\", 32_767)),
            Err(NamingError::PathTooLong)
        );
        // The suffix pushes the name over the limit: reported, not truncated.
        let output = bg_remove(&format!(r"C:\{}.jpg", "가".repeat(250)), None).unwrap();
        let error =
            resolve_output_path(r"C:\", &output, OnConflict::Rename, &[], |_| false).unwrap_err();
        assert_eq!(JobError::from(error).code, ErrorCode::OutputPathTooLong);
    }

    #[test]
    fn invalid_paths() {
        for path in [
            "",
            "a.pdf",
            r"\a.pdf",
            "C:",
            "C:a.pdf",
            r"C:\a\..\b.pdf",
            r"C:\.\b.pdf",
            r"C:\a\\b",
            r"\\server",
            r"\\.\COM1",
            r"\\?\a",
            "/home/a.pdf",
        ] {
            assert_eq!(to_fs_path(path), Err(NamingError::InvalidPath), "{path:?}");
        }
        for path in [
            r"C:\",
            r"C:\a\",
            r"\\server\share",
            r"\\?\unc\server\share\a",
        ] {
            assert_eq!(to_fs_path(path), Ok(path.to_owned()), "{path:?}");
        }
    }

    #[test]
    fn temp_names_contain_the_job_id() {
        let id = JobId::try_from("01JF8Z0M3N4P5Q6R7S8T9V0W1X".to_owned()).unwrap();
        assert_eq!(
            temp_file_name(&id, 3),
            ".~andomi-01JF8Z0M3N4P5Q6R7S8T9V0W1X-3.tmp"
        );
    }
}
