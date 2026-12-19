//! 사용하지 않음. rhwp 경로 실기 검증 후 삭제(docs/design/rhwp-migration.md §3.4).
//! Late-bound automation of an already open Hancom document. No COM
//! interfaces cross the apartment boundary, including in errors or logs.
use andomi_docfmt::driver::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use windows::{
    core::{w, Interface, BOOL, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT},
        System::{
            Com::*,
            Ole::GetActiveObject,
            Threading::*,
            Variant::{VARIANT as V, VT_BSTR, VT_EMPTY, VT_NULL},
        },
        UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*},
    },
};

type ResultH<T> = Result<T, HwpError>;
type Reply<T> = Result<T, &'static str>;
type Job = Box<dyn FnOnce(&mut Option<ComDriver>) + Send>;

#[derive(Default)]
struct Shared {
    generation: AtomicU64,
    disconnected: AtomicBool,
    hwnd: AtomicIsize,
    busy: AtomicBool,
}

#[derive(Default)]
pub struct HwpSta {
    shared: Arc<Shared>,
    sender: Mutex<Option<mpsc::Sender<Job>>>,
}

struct Permit(Arc<Shared>);
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.busy.store(false, SeqCst);
    }
}

impl HwpSta {
    pub fn hwnd(&self) -> isize {
        self.shared.hwnd.load(SeqCst)
    }

    pub fn reset(&self) {
        let mut sender = self.sender.lock().unwrap_or_else(|e| e.into_inner());
        self.shared.generation.fetch_add(1, SeqCst);
        self.shared.disconnected.store(false, SeqCst);
        self.shared.hwnd.store(0, SeqCst);
        *sender = None;
    }

    // Called from spawn_blocking. A timed out request still owns its permit
    // until the in-flight Invoke returns: never run two edits concurrently.
    pub fn call<T: Send + 'static>(
        &self,
        timeout: Duration,
        job: impl FnOnce(&mut ComDriver) -> Reply<T> + Send + 'static,
    ) -> Reply<T> {
        let mut sender = self.sender.lock().map_err(|_| "hwp_failed")?;
        let shared = self.shared.clone();
        if shared.disconnected.load(SeqCst) {
            return Err("hwp_not_running");
        }
        if shared.busy.swap(true, SeqCst) {
            return Err("hwp_busy");
        }
        let permit = Permit(shared.clone());
        if sender.is_none() {
            let (tx, rx) = mpsc::channel();
            std::thread::Builder::new()
                .name("hwp-sta".into())
                .spawn(move || apartment(rx))
                .map_err(|_| "hwp_failed")?;
            *sender = Some(tx);
        }
        let generation = shared.generation.load(SeqCst);
        let deadline = Instant::now() + timeout;
        let (tx, rx) = mpsc::channel();
        let work: Job = Box::new(move |slot| {
            let result = (|| {
                if slot.is_none() {
                    *slot = Some(
                        ComDriver::connect(shared.clone(), generation, deadline)
                            .map_err(HwpError::code)?,
                    );
                }
                let driver = slot.as_mut().ok_or("hwp_not_running")?;
                driver.deadline = deadline;
                driver.guard().map_err(HwpError::code)?;
                shared.hwnd.store(driver.hwnd.0 as isize, SeqCst);
                driver.check_window().map_err(HwpError::code)?;
                driver.document = None;
                driver.selected = None;
                job(driver)
            })();
            if matches!(result, Err("hwp_not_running"))
                && slot.is_some()
                && shared.generation.load(SeqCst) == generation
            {
                shared.disconnected.store(true, SeqCst);
            }
            if matches!(result, Err("hwp_not_running" | "hwp_unresponsive"))
                || shared.generation.load(SeqCst) != generation
            {
                shared.hwnd.store(0, SeqCst);
                *slot = None;
            }
            drop(permit);
            let _ = tx.send(result);
        });
        if sender.as_ref().ok_or("hwp_failed")?.send(work).is_err() {
            *sender = None;
            return Err("hwp_failed");
        }
        drop(sender);
        match rx.recv_timeout(timeout) {
            Ok(reply) => reply,
            Err(error) => {
                self.reset();
                Err(match error {
                    mpsc::RecvTimeoutError::Timeout => "hwp_unresponsive",
                    mpsc::RecvTimeoutError::Disconnected => "hwp_failed",
                })
            }
        }
    }
}

fn apartment(rx: mpsc::Receiver<Job>) {
    // SAFETY: this thread exclusively owns all interfaces; release them
    // before balancing the successful initialization on this same thread.
    unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        let mut slot = None;
        loop {
            match rx.try_recv() {
                Ok(job) => job(&mut slot),
                Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {
                    MsgWaitForMultipleObjectsEx(None, 25, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
            }
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        drop(slot);
        CoUninitialize();
    }
}

fn com_error(e: windows::core::Error) -> HwpError {
    match e.code().0 as u32 {
        0x80010108 | 0x800706ba | 0x800706be | 0x800401fd => HwpError::NotRunning,
        0x80010001 | 0x8001010a => HwpError::Busy,
        0x80070005 => HwpError::SecurityDenied,
        _ => HwpError::Failed,
    }
}

struct Dispatch {
    raw: IDispatch,
    ids: RefCell<HashMap<&'static str, i32>>,
}

impl Dispatch {
    fn new(raw: IDispatch) -> Self {
        Self {
            raw,
            ids: RefCell::default(),
        }
    }

    fn invoke(&self, name: &'static str, flags: DISPATCH_FLAGS, args: &mut [V]) -> ResultH<V> {
        let id = if let Some(&id) = self.ids.borrow().get(name) {
            id
        } else {
            let wide = HSTRING::from(name);
            let mut id = 0;
            // SAFETY: the name and result outlive the synchronous COM call.
            unsafe {
                self.raw
                    .GetIDsOfNames(&GUID::zeroed(), &PCWSTR(wide.as_ptr()), 1, 0x400, &mut id)
            }
            .map_err(com_error)?;
            id
        };
        self.ids.borrow_mut().insert(name, id);
        args.reverse();
        let params = DISPPARAMS {
            rgvarg: args.as_mut_ptr(),
            cArgs: args.len() as u32,
            ..Default::default()
        };
        let mut result = V::default();
        // SAFETY: contiguous, owned VARIANTs remain live through Invoke.
        unsafe {
            self.raw.Invoke(
                id,
                &GUID::zeroed(),
                0x400,
                flags,
                &params,
                Some(&mut result),
                None,
                None,
            )
        }
        .map_err(com_error)?;
        Ok(result)
    }

    fn get(&self, name: &'static str) -> ResultH<V> {
        self.invoke(name, DISPATCH_PROPERTYGET, &mut [])
    }
    fn object(&self, name: &'static str) -> ResultH<Self> {
        object(self.get(name)?)
    }
    fn call(&self, name: &'static str, args: &mut [V]) -> ResultH<V> {
        self.invoke(name, DISPATCH_METHOD, args)
    }
    fn perform(&self, name: &'static str, args: &mut [V]) -> ResultH<()> {
        let result = self.call(name, args)?;
        if result.is_empty() || bool::try_from(&result).map_err(com_error)? {
            Ok(())
        } else {
            Err(HwpError::Failed)
        }
    }
    fn field(&self, name: &'static str) -> ResultH<V> {
        self.invoke(
            "Item",
            DISPATCH_METHOD | DISPATCH_PROPERTYGET,
            &mut [name.into()],
        )
    }
    fn arg(&self) -> V {
        self.raw.clone().into()
    }
    fn position(&self) -> ResultH<ListPos> {
        Ok(ListPos {
            list: number(self.field("List")?)?,
            para: number(self.field("Para")?)?,
            pos: number(self.field("Pos")?)?,
        })
    }
}

fn number(v: V) -> ResultH<i32> {
    i32::try_from(&v).map_err(com_error)
}
fn object(v: V) -> ResultH<Dispatch> {
    IDispatch::try_from(&v)
        .map(Dispatch::new)
        .map_err(com_error)
}
fn string(v: V) -> ResultH<String> {
    if v.vt() != VT_BSTR {
        return Err(HwpError::Failed);
    }
    // SAFETY: checked the tag. Borrow the BSTR while its owning VARIANT lives.
    Ok(unsafe { v.Anonymous.Anonymous.Anonymous.bstrVal.to_string() })
}

unsafe extern "system" fn collect_window(hwnd: HWND, param: LPARAM) -> BOOL {
    // SAFETY: EnumWindows is synchronous; param points to the caller's vec.
    unsafe {
        if IsWindowVisible(hwnd).as_bool() && GetWindow(hwnd, GW_OWNER).is_err() {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut path = [0u16; 1024];
                let mut len = path.len() as u32;
                let queried = QueryFullProcessImageNameW(
                    process,
                    PROCESS_NAME_FORMAT(0),
                    PWSTR(path.as_mut_ptr()),
                    &mut len,
                );
                let _ = CloseHandle(process);
                if queried.is_ok()
                    && String::from_utf16_lossy(&path[..len as usize])
                        .rsplit('\\')
                        .next()
                        .is_some_and(|file| file.eq_ignore_ascii_case("hwp.exe"))
                {
                    (*(param.0 as *mut Vec<HWND>)).push(hwnd);
                }
            }
        }
        BOOL(1)
    }
}

fn windows_in_order() -> ResultH<Vec<HWND>> {
    let mut windows = Vec::new();
    unsafe {
        EnumWindows(
            Some(collect_window),
            LPARAM(&mut windows as *mut Vec<HWND> as isize),
        )
    }
    .map_err(com_error)?;
    Ok(windows)
}

fn running_objects(clsid: &GUID) -> ResultH<Vec<Dispatch>> {
    let mut objects = Vec::new();
    // SAFETY: called on the initialized STA. ROT names are allocated with
    // the task allocator; release even names we do not recognize.
    unsafe {
        let rot = GetRunningObjectTable(0).map_err(com_error)?;
        let ctx = CreateBindCtx(0).map_err(com_error)?;
        let iter = rot.EnumRunning().map_err(com_error)?;
        let mut item = [None];
        while iter.Next(&mut item, None).0 == 0 {
            let Some(moniker) = item[0].take() else { break };
            let Ok(name) = moniker.GetDisplayName(&ctx, None) else {
                continue;
            };
            let matched =
                !name.is_null() && name.to_string().is_ok_and(|s| s.starts_with("!HwpObject."));
            CoTaskMemFree(Some(name.0.cast()));
            if matched {
                if let Ok(obj) = rot.GetObject(&moniker).and_then(|o| o.cast::<IDispatch>()) {
                    objects.push(Dispatch::new(obj));
                }
            }
        }
        if objects.is_empty() {
            let mut active = None;
            GetActiveObject(clsid, None, &mut active).map_err(|_| HwpError::NotRunning)?;
            let raw = active
                .ok_or(HwpError::NotRunning)?
                .cast()
                .map_err(com_error)?;
            objects.push(Dispatch::new(raw));
        }
    }
    Ok(objects)
}

fn matches_window(obj: &Dispatch, hwnd: HWND) -> ResultH<bool> {
    let win = obj.object("XHwpWindows")?.object("Active_XHwpWindow")?;
    let mut rc = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rc) }.map_err(com_error)?;
    for (field, value) in [
        ("Left", rc.left),
        ("Top", rc.top),
        ("Width", rc.right - rc.left),
        ("Height", rc.bottom - rc.top),
    ] {
        if number(win.get(field)?)?.abs_diff(value) > 4 {
            return Ok(false);
        }
    }
    Ok(true)
}

pub struct ComDriver {
    shared: Arc<Shared>,
    generation: u64,
    deadline: Instant,
    hwnd: HWND,
    hwp: Dispatch,
    document: Option<u64>,
    selected: Option<Range>,
}

impl ComDriver {
    fn connect(shared: Arc<Shared>, generation: u64, deadline: Instant) -> ResultH<Self> {
        let clsid = unsafe {
            CLSIDFromProgID(w!("HWPFrame.HwpObject"))
                .or_else(|_| CLSIDFromProgID(w!("HwpFrame.HwpObject.2")))
        }
        .map_err(|_| HwpError::NotInstalled)?;
        let windows = windows_in_order()?;
        let hwnd = *windows.first().ok_or(HwpError::NotRunning)?;
        if !unsafe { IsWindowEnabled(hwnd) }.as_bool() {
            return Err(HwpError::Busy);
        }
        let mut objects = running_objects(&clsid)?;
        let hwp = if objects.len() == 1 && windows.len() == 1 {
            objects.remove(0)
        } else {
            let mut matched = objects
                .into_iter()
                .filter(|o| matches_window(o, hwnd).unwrap_or(false));
            let first = matched.next().ok_or(HwpError::NotRunning)?;
            if matched.next().is_some() {
                return Err(HwpError::NotRunning);
            }
            first
        };
        Ok(Self {
            shared,
            generation,
            deadline,
            hwnd,
            hwp,
            document: None,
            selected: None,
        })
    }

    fn guard(&self) -> ResultH<()> {
        if self.generation != self.shared.generation.load(SeqCst) || Instant::now() >= self.deadline
        {
            return Err(HwpError::Unresponsive);
        }
        if !unsafe { IsWindow(Some(self.hwnd)) }.as_bool() {
            return Err(HwpError::NotRunning);
        }
        if !unsafe { IsWindowEnabled(self.hwnd) }.as_bool() {
            return Err(HwpError::Busy);
        }
        Ok(())
    }

    fn check_window(&self) -> ResultH<()> {
        let windows = windows_in_order()?;
        if windows.first() != Some(&self.hwnd)
            || (windows.len() > 1 && !matches_window(&self.hwp, self.hwnd)?)
        {
            return Err(HwpError::NotRunning);
        }
        Ok(())
    }

    fn doc_key(&self) -> ResultH<u64> {
        let doc = self
            .hwp
            .object("XHwpDocuments")?
            .object("Active_XHwpDocument")?;
        let id = number(doc.get("DocumentID")?)?;
        let mut hash = DefaultHasher::new();
        (self.hwnd.0 as isize, id).hash(&mut hash);
        if let Ok(path) = doc.get("Path").and_then(string) {
            path.hash(&mut hash);
        }
        Ok(hash.finish())
    }

    fn check_doc(&mut self) -> ResultH<u64> {
        self.guard()?;
        let key = self.doc_key()?;
        if self.document.replace(key).is_some_and(|old| old != key) {
            return Err(HwpError::NotRunning);
        }
        self.guard()?;
        Ok(key)
    }

    fn writable(&mut self) -> ResultH<()> {
        self.check_doc()?;
        if matches!(number(self.hwp.get("EditMode")?)?, 0 | 16) {
            return Err(HwpError::Readonly);
        }
        self.guard()
    }

    fn current_range(&self) -> ResultH<Range> {
        match number(self.hwp.get("SelectionMode")?)? & 15 {
            0 => {
                let pos = object(self.hwp.call("GetPosBySet", &mut [])?)?.position()?;
                Ok(Range {
                    start: pos,
                    end: pos,
                })
            }
            1 => {
                let make = || object(self.hwp.call("CreateSet", &mut ["ListParaPos".into()])?);
                let (a, b) = (make()?, make()?);
                self.hwp
                    .perform("GetSelectedPosBySet", &mut [a.arg(), b.arg()])?;
                let (a, b) = (a.position()?, b.position()?);
                if a.list != b.list {
                    return Err(HwpError::UnsupportedSelection);
                }
                Ok(Range {
                    start: a.min(b),
                    end: a.max(b),
                })
            }
            _ => Err(HwpError::UnsupportedSelection),
        }
    }

    fn scan(&self) -> ResultH<Vec<ReadBlock>> {
        if number(self.hwp.get("SelectionMode")?)? & 15 != 1 {
            return Err(HwpError::UnsupportedSelection);
        }
        let set = object(self.hwp.call("CreateSet", &mut ["GetText".into()])?)?;
        self.hwp
            .perform("InitScan", &mut [0x07i32.into(), 0xffi32.into()])?;
        let result = (|| {
            let mut text = String::new();
            for _ in 0..20000 {
                self.guard()?;
                let code = number(self.hwp.call("GetTextBySet", &mut [set.arg()])?)?;
                match code {
                    0 | 1 => return Ok(Some(text)),
                    2 | 3 => {
                        text.push_str(&string(set.field("Text")?)?);
                        if text.len() > 1_048_576 {
                            return Err(HwpError::TooLarge);
                        }
                    }
                    4 | 5 => return Ok(None),
                    _ => return Err(HwpError::Failed),
                }
            }
            Err(HwpError::TooLarge)
        })();
        let released = self.hwp.call("ReleaseScan", &mut []);
        let text = result?;
        released?;
        if let Some(text) = text {
            let clean = text.strip_suffix("\r\n").unwrap_or(&text);
            return Ok(clean
                .split("\r\n")
                .map(|s| ReadBlock::Paragraph(s.to_string()))
                .collect());
        }
        // Structured selection only. The HTML is parsed in memory as inert
        // data, never opened by a browser or returned to the webview.
        self.guard()?;
        if number(self.hwp.get("SelectionMode")?)? & 15 != 1 {
            return Err(HwpError::UnsupportedSelection);
        }
        let html = string(
            self.hwp
                .call("GetTextFile", &mut ["HTML".into(), "saveblock".into()])?,
        )?;
        table_blocks(&html)
    }
}

fn table_blocks(html: &str) -> ResultH<Vec<ReadBlock>> {
    if html.len() > 4 * 1024 * 1024 {
        return Err(HwpError::TooLarge);
    }
    let document = dom_query::Document::from(html);
    if document.select("body table").is_empty()
        || document
            .select(
                "table table, script, [rowspan]:not([rowspan='1']), [colspan]:not([colspan='1'])",
            )
            .exists()
    {
        return Err(HwpError::UnsupportedSelection);
    }
    // The blocks below are also used to fingerprint an editable range. A
    // partial read could authenticate a changed range and erase unseen text.
    // Validate every node before extracting paragraphs or cell contents.
    let body = document.select("body");
    let body = body.get(0).ok_or(HwpError::UnsupportedSelection)?;
    for node in body.descendants_it() {
        if node.is_comment() {
            continue;
        }
        let parent = node.parent().ok_or(HwpError::UnsupportedSelection)?;
        let parent_name = parent.node_name().ok_or(HwpError::UnsupportedSelection)?;
        let structural = matches!(
            parent_name.as_ref(),
            "body" | "div" | "table" | "thead" | "tbody" | "tfoot" | "tr" | "colgroup"
        );
        if node.is_text() {
            // Only HTML formatting whitespace may sit between blocks.
            if structural && !node.text().bytes().all(|b| b.is_ascii_whitespace()) {
                return Err(HwpError::UnsupportedSelection);
            }
            continue;
        }
        let name = node.node_name().ok_or(HwpError::UnsupportedSelection)?;
        let accepted = match name.as_ref() {
            "div" | "table" => matches!(parent_name.as_ref(), "body" | "div"),
            "p" => matches!(parent_name.as_ref(), "body" | "div" | "td" | "th"),
            "td" | "th" => {
                // A cell is either inline content or a sequence of paragraphs.
                // Mixing these would drop siblings when joining the paragraphs.
                let paragraphs = node.children_it(false).any(|child| child.has_name("p"));
                !paragraphs
                    || node.children_it(false).all(|child| {
                        child.has_name("p")
                            || child.is_comment()
                            || (child.is_text()
                                && child.text().bytes().all(|b| b.is_ascii_whitespace()))
                    })
            }
            "thead" | "tbody" | "tfoot" | "tr" | "colgroup" | "col" => true,
            "span" | "font" | "strong" | "b" | "i" | "u" | "s" | "em" | "sup" | "sub" | "a" => {
                !structural
            }
            // In particular, text() would silently collapse <br> and <hr>.
            _ => false,
        };
        if !accepted {
            return Err(HwpError::UnsupportedSelection);
        }
    }
    let mut blocks = Vec::new();
    for node in document.select("body p, body table").iter() {
        if node.is("table p") {
            continue;
        }
        if node.is("p") {
            blocks.push(ReadBlock::Paragraph(node.text().to_string()));
            continue;
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in node.select("tr").iter() {
            let cells: Vec<_> = row
                .select("td, th")
                .iter()
                .map(|cell| {
                    let paras = cell.select("p");
                    if paras.is_empty() {
                        cell.text().to_string()
                    } else {
                        paras
                            .iter()
                            .map(|p| p.text().to_string())
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                })
                .collect();
            if cells.is_empty() || rows.first().is_some_and(|r| r.len() != cells.len()) {
                return Err(HwpError::UnsupportedSelection);
            }
            rows.push(cells);
        }
        if rows.is_empty() {
            return Err(HwpError::UnsupportedSelection);
        }
        blocks.push(ReadBlock::Table(rows));
    }
    Ok(blocks)
}

fn logo() -> Option<(PathBuf, SizeHu)> {
    use std::os::windows::fs::MetadataExt;
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("kr.or.auc.andomi.spike-s1s2");
    let path = dir.join("docs-logo.png");
    if !path.is_absolute() || dir.symlink_metadata().ok()?.file_attributes() & 0x400 != 0 {
        return None;
    }
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.file_attributes() & 0x400 != 0 || info.len() > 2 * 1024 * 1024 {
        return None;
    }
    let file = std::fs::File::open(&path).ok()?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file))
        .read_info()
        .ok()?;
    let (width, height) = reader.info().size();
    if width > 4096 || height > 4096 || reader.info().animation_control.is_some() {
        return None;
    }
    while reader.next_row().ok()?.is_some() {}
    Some((
        path,
        SizeHu {
            width: width as i32,
            height: height as i32,
        },
    ))
}

pub fn logo_size(width_mm: f64) -> Option<SizeHu> {
    if !(1.0..=200.0).contains(&width_mm) {
        return None;
    }
    let (_, pixels) = logo()?;
    let width = (width_mm * 7200.0 / 25.4).round() as i32;
    let height =
        (f64::from(width) * f64::from(pixels.height) / f64::from(pixels.width)).round() as i32;
    (1..=56700)
        .contains(&height)
        .then_some(SizeHu { width, height })
}

impl HwpDriver for ComDriver {
    fn status(&mut self) -> ResultH<HwpStatus> {
        self.guard()?;
        let mode = number(self.hwp.get("EditMode")?)?;
        let version = self
            .hwp
            .get("Version")
            .and_then(string)
            .ok()
            .filter(|v| v.len() <= 32 && v.chars().all(|c| c.is_ascii_digit() || c == '.'));
        Ok(HwpStatus {
            hwp: if matches!(mode, 0 | 16) {
                HwpState::Readonly
            } else {
                HwpState::Connected
            },
            version,
            security_module: false,
        })
    }

    fn selection(&mut self) -> ResultH<Selection> {
        let doc_key = self.check_doc()?;
        let range = self.current_range()?;
        Ok(Selection { range, doc_key })
    }

    fn paragraph_text(&mut self, at: ParaRef) -> ResultH<String> {
        let saved = self.selection()?.range;
        let start = ListPos {
            list: at.list,
            para: at.para,
            pos: 0,
        };
        let result = (|| {
            self.select(Range { start, end: start })?;
            if self
                .hwp
                .object("HAction")?
                .perform("Run", &mut ["MoveSelParaEnd".into()])
                .is_err()
            {
                // An empty paragraph may refuse MoveSelParaEnd. Confirm
                // that its end is the very same position before accepting it.
                self.check_doc()?;
                let end = ListPos { pos: -1, ..start };
                self.hwp.perform(
                    "SetPos",
                    &mut [end.list.into(), end.para.into(), end.pos.into()],
                )?;
                if self.current_range()?.start == start {
                    return Ok(String::new());
                }
                return Err(HwpError::Failed);
            }
            let range = self.current_range()?;
            if range.start == range.end {
                return Ok(String::new());
            }
            if range.start != start || range.end.para != at.para {
                return Err(HwpError::UnsupportedSelection);
            }
            match &self.scan()?[..] {
                [ReadBlock::Paragraph(s)] => Ok(s.clone()),
                _ => Err(HwpError::UnsupportedSelection),
            }
        })();
        self.select(saved)?;
        result
    }

    fn select(&mut self, range: Range) -> ResultH<()> {
        self.check_doc()?;
        let Range { start: a, end: b } = range;
        if a.list != b.list || a > b || a.para < 0 || a.pos < 0 || b.pos < 0 {
            return Err(HwpError::UnsupportedSelection);
        }
        self.selected = None;
        match number(self.hwp.get("SelectionMode")?)? & 15 {
            0 => (),
            1 => self
                .hwp
                .object("HAction")?
                .perform("Run", &mut ["Cancel".into()])?,
            _ => return Err(HwpError::UnsupportedSelection),
        }
        self.guard()?;
        self.hwp
            .perform("SetPos", &mut [a.list.into(), a.para.into(), a.pos.into()])?;
        if a != b {
            self.guard()?;
            self.hwp.perform(
                "SelectText",
                &mut [a.para.into(), a.pos.into(), b.para.into(), b.pos.into()],
            )?;
        }
        if self.current_range()? != range {
            return Err(HwpError::UnsupportedSelection);
        }
        self.selected = Some(range);
        Ok(())
    }

    fn run(&mut self, action: &'static str) -> ResultH<()> {
        if !allowed_run(action) {
            return Err(HwpError::Failed);
        }
        self.writable()?;
        if action == "Delete" {
            let current = self.current_range()?;
            if self.selected.take() != Some(current) || current.start == current.end {
                return Err(HwpError::UnsupportedSelection);
            }
        }
        let actions = self.hwp.object("HAction")?;
        self.guard()?;
        actions.perform("Run", &mut [action.into()])
    }

    fn execute(&mut self, action: &'static str, items: &[(&'static str, Value)]) -> ResultH<()> {
        if !allowed_execute(action, items) {
            return Err(HwpError::Failed);
        }
        self.writable()?;
        let act = object(self.hwp.call("CreateAction", &mut [action.into()])?)?;
        let set = object(act.call("CreateSet", &mut [])?)?;
        act.perform("GetDefault", &mut [set.arg()])?;
        for (field, value) in items {
            let val = match value {
                Value::Int(v) => (*v).into(),
                Value::Bool(v) => (*v).into(),
                Value::Text(v) => v.as_str().into(),
            };
            set.perform("SetItem", &mut [(*field).into(), val])?;
        }
        self.check_doc()?;
        act.perform("Execute", &mut [set.arg()])
    }

    fn insert_text(&mut self, text: &str) -> ResultH<()> {
        if text.is_empty() {
            return Ok(());
        }
        self.execute("InsertText", &[("Text", Value::Text(text.into()))])
    }

    fn insert_picture(&mut self, LogoAsset::Organization: LogoAsset, size: SizeHu) -> ResultH<()> {
        let (path, _) = logo().ok_or(HwpError::SecurityDenied)?;
        let path = path.to_str().ok_or(HwpError::SecurityDenied)?;
        self.writable()?;
        let mm = |hu: i32| V::from(hu as f64 * 25.4 / 7200.0);
        let result = self.hwp.call(
            "InsertPicture",
            &mut [
                path.into(),
                true.into(),
                1i32.into(),
                false.into(),
                false.into(),
                0i32.into(),
                mm(size.width),
                mm(size.height),
            ],
        )?;
        if matches!(result.vt(), VT_EMPTY | VT_NULL) || IDispatch::try_from(&result).is_err() {
            return Err(HwpError::SecurityDenied);
        }
        Ok(())
    }

    fn read_range(&mut self, range: Range) -> ResultH<Vec<ReadBlock>> {
        if range.start == range.end {
            return Ok(Vec::new());
        }
        let saved = self.selection()?.range;
        if saved == range {
            return self.scan();
        }
        let result = self.select(range).and_then(|_| self.scan());
        self.select(saved)?;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_and_disconnected_requests_never_enqueue_edits() {
        let sta = HwpSta::default();
        sta.shared.busy.store(true, SeqCst);
        assert_eq!(
            sta.call::<()>(Duration::from_secs(1), |_| panic!()),
            Err("hwp_busy")
        );
        sta.shared.busy.store(false, SeqCst);
        sta.shared.disconnected.store(true, SeqCst);
        assert_eq!(
            sta.call::<()>(Duration::from_secs(1), |_| panic!()),
            Err("hwp_not_running")
        );
        assert!(sta.sender.lock().unwrap().is_none());
        sta.reset();
        assert!(!sta.shared.disconnected.load(SeqCst));
    }

    #[test]
    fn dispatch_smoke() {
        // Only this standalone test instantiates a COM component.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            {
                let id = CLSIDFromProgID(w!("Scripting.Dictionary")).unwrap();
                let dict =
                    Dispatch::new(CoCreateInstance(&id, None, CLSCTX_INPROC_SERVER).unwrap());
                dict.call("Add", &mut ["key".into(), "한글".into()])
                    .unwrap();
                assert_eq!(number(dict.get("Count").unwrap()), Ok(1));
                assert_eq!(string(dict.field("key").unwrap()).unwrap(), "한글");
                assert_eq!(number(dict.get("Count").unwrap()), Ok(1));
            }
            CoUninitialize();
        }
    }

    #[test]
    fn absent_hwp_does_not_start_an_instance() {
        if !windows_in_order().unwrap().is_empty() {
            return;
        }
        let sta = HwpSta::default();
        let result = sta.call(Duration::from_secs(10), |_| Ok(()));
        assert!(matches!(
            result,
            Err("hwp_not_installed" | "hwp_not_running")
        ));
        assert_eq!(sta.hwnd(), 0);
        sta.reset();
    }

    #[test]
    fn structured_selection() {
        let html = "<p>전</p><table><tr><td><p>A &amp; B</p></td><td>둘</td></tr></table><p>후</p>";
        assert_eq!(
            table_blocks(html).unwrap(),
            vec![
                ReadBlock::Paragraph("전".into()),
                ReadBlock::Table(vec![vec!["A & B".into(), "둘".into()]]),
                ReadBlock::Paragraph("후".into()),
            ]
        );
        assert!(table_blocks("<table><tr><td colspan='2'>x</td></tr></table>").is_err());
    }

    #[test]
    fn reject_partial_selection_fingerprints() {
        for html in [
            "<div>문단</div><table><tr><td>가</td></tr></table>",
            "<table><tr><td><p>가</p>부연</td></tr></table>",
            "<table><tr><td><span>부연</span><p>가</p></td></tr></table>",
            "<table><tr><td>가<br>나</td></tr></table>",
            "<p>가<br>나</p><table><tr><td>다</td></tr></table>",
            "<table><caption>제목</caption><tr><td>가</td></tr></table>",
            "<table><tr><td>가</td></tr></table>후기",
        ] {
            assert_eq!(
                table_blocks(html),
                Err(HwpError::UnsupportedSelection),
                "{html}"
            );
        }
        let html = "<div><p><span>문단</span></p>\n<table><tr><td>\n<p>가</p>\n<p><b>나</b></p>\n</td></tr></table></div>";
        assert_eq!(
            table_blocks(html).unwrap(),
            vec![
                ReadBlock::Paragraph("문단".into()),
                ReadBlock::Table(vec![vec!["가\n나".into()]])
            ]
        );
    }
}
