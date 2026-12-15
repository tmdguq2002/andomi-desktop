// Window enumeration and path reading follow wry's `webview2/drag_drop.rs` (MIT OR Apache-2.0,
// Copyright 2020-2023 Tauri Programme within The Commons Conservancy).

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller4;
use windows::Win32::Foundation::{HWND, LPARAM, POINTL};
use windows::Win32::System::Com::{
    CoTaskMemFree, IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop, CF_HDROP, DROPEFFECT,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{
    DragQueryFileW, IShellItemArray, SHCreateShellItemArrayFromDataObject, HDROP, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
use windows_core::{implement, Interface, Ref, BOOL};

use crate::{answer, DropEvent, ScreenPoint, COPY, NONE};

struct Handler {
    accepts: Box<dyn Fn(ScreenPoint) -> bool + Send + Sync>,
    notify: Box<dyn Fn(DropEvent) + Send + Sync>,
}

/// Replaces every drop target of the window and its webview with ours.
///
/// Call once from `setup`. `accepts` runs inside the OLE callback on the main thread: it must
/// be quick and must not touch windows or the webview. `notify` runs there too, so hand the
/// event over to a queue. `installed` gets the number of windows that took the target; zero
/// means that drops do not work (but are not accepted either).
pub fn install(
    window: &WebviewWindow,
    accepts: impl Fn(ScreenPoint) -> bool + Send + Sync + 'static,
    notify: impl Fn(DropEvent) + Send + Sync + 'static,
    installed: impl FnOnce(usize) + Send + 'static,
) -> tauri::Result<()> {
    let top = window.hwnd()?.0 as isize;
    let handler = Arc::new(Handler {
        accepts: Box::new(accepts),
        notify: Box::new(notify),
    });
    window.with_webview(move |webview| {
        // SAFETY: runs on the main thread, which owns these windows and their webview.
        let count = unsafe {
            // Without this the page would take drops itself.
            let _ = webview
                .controller()
                .cast::<ICoreWebView2Controller4>()
                .and_then(|c| c.SetAllowExternalDrop(false));
            let _ = OleInitialize(None);
            register_tree(HWND(top as _), &handler)
        };
        installed(count);
    })
}

/// OLE asks the window under the cursor first and then its parents. The webview's inner
/// windows have targets of their own, so each of them has to be replaced.
unsafe fn register_tree(top: HWND, handler: &Arc<Handler>) -> usize {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(hwnd) };
        true.into()
    }
    let mut windows = vec![top];
    unsafe {
        let _ = EnumChildWindows(
            Some(top),
            Some(collect),
            LPARAM(&mut windows as *mut _ as isize),
        );
        windows
            .into_iter()
            .filter(|&hwnd| {
                let target: IDropTarget = Target {
                    handler: handler.clone(),
                    session: Mutex::new(None),
                }
                .into();
                let _ = RevokeDragDrop(hwnd);
                RegisterDragDrop(hwnd, &target).is_ok()
            })
            .count()
    }
}

#[implement(IDropTarget)]
struct Target {
    handler: Arc<Handler>,
    /// Last point of a drag we may copy from; `None` for text, virtual files and move-only
    /// sources, which are refused without telling the app.
    session: Mutex<Option<ScreenPoint>>,
}

impl Target {
    /// Writes the answer for `at` and returns whether it was "copy".
    unsafe fn reply(&self, at: ScreenPoint, effect: *mut DROPEFFECT) -> bool {
        let allowed = unsafe { (*effect).0 };
        // Safe answer first, in case `accepts` panics.
        unsafe { *effect = DROPEFFECT(NONE) };
        let value = answer(allowed, (self.handler.accepts)(at));
        unsafe { *effect = DROPEFFECT(value) };
        value == COPY
    }
}

impl From<&POINTL> for ScreenPoint {
    fn from(p: &POINTL) -> Self {
        ScreenPoint { x: p.x, y: p.y }
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let at = pt.into();
        let copy_allowed = unsafe { (*effect).0 } & COPY != 0;
        let paths = match data.as_ref() {
            Some(d) if copy_allowed => unsafe { file_paths(d) },
            _ => Vec::new(),
        };
        if paths.is_empty() {
            *self.session.lock().unwrap() = None;
            unsafe { *effect = DROPEFFECT(NONE) };
            return Ok(());
        }
        *self.session.lock().unwrap() = Some(at);
        unsafe { self.reply(at, effect) };
        (self.handler.notify)(DropEvent::Enter { paths, at });
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let at = pt.into();
        {
            let mut session = self.session.lock().unwrap();
            if session.is_none() {
                unsafe { *effect = DROPEFFECT(NONE) };
                return Ok(());
            }
            *session = Some(at);
        }
        unsafe { self.reply(at, effect) };
        (self.handler.notify)(DropEvent::Over { at });
        Ok(())
    }

    fn DragLeave(&self) -> windows_core::Result<()> {
        if let Some(at) = self.session.lock().unwrap().take() {
            // OLE calls DragLeave instead of Drop when the last answer was "none". The button
            // tells a refused drop from leaving the window and from Esc.
            let down = |key: u16| unsafe { GetAsyncKeyState(key as i32) } < 0;
            (self.handler.notify)(if down(VK_LBUTTON.0) || down(VK_RBUTTON.0) {
                DropEvent::Leave
            } else {
                DropEvent::Refused { at }
            });
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let at = pt.into();
        let active = self.session.lock().unwrap().take().is_some();
        let paths = match data.as_ref() {
            Some(d) if active => unsafe { file_paths(d) },
            _ => Vec::new(),
        };
        if paths.is_empty() {
            unsafe { *effect = DROPEFFECT(NONE) };
            if active {
                (self.handler.notify)(DropEvent::Refused { at });
            }
            return Ok(());
        }
        (self.handler.notify)(if unsafe { self.reply(at, effect) } {
            DropEvent::Drop { paths, at }
        } else {
            DropEvent::Refused { at }
        });
        Ok(())
    }
}

/// Files on disk in `data`; empty for text and for virtual files such as mail attachments.
unsafe fn file_paths(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            // Explorer offers no CF_HDROP when a path is longer than MAX_PATH.
            return shell_item_paths(data).unwrap_or_default();
        };
        let drop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let paths = (0..count)
            .map(|i| {
                let len = DragQueryFileW(drop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(drop, i, Some(&mut buf));
                OsString::from_wide(&buf[..len]).into()
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        paths
    }
}

unsafe fn shell_item_paths(data: &IDataObject) -> windows_core::Result<Vec<PathBuf>> {
    unsafe {
        let items: IShellItemArray = SHCreateShellItemArrayFromDataObject(data)?;
        let mut paths = Vec::new();
        for i in 0..items.GetCount()? {
            // Fails for items that are not files on disk.
            if let Ok(name) = items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH) {
                paths.push(OsString::from_wide(name.as_wide()).into());
                CoTaskMemFree(Some(name.0 as _));
            }
        }
        Ok(paths)
    }
}
