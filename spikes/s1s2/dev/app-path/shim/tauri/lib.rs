//! Just enough of Tauri for the app's command functions: managed state, two
//! windows, events (printed as JSON lines) and the blocking pool.
use std::{
    any::{Any, TypeId},
    collections::HashMap,
    ops::Deref,
    path::PathBuf,
    sync::{Arc, Mutex},
};
pub use url::Url;
type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
struct Inner {
    state: Mutex<HashMap<TypeId, &'static (dyn Any + Send + Sync)>>,
}
#[derive(Clone, Default)]
pub struct AppHandle(Arc<Inner>);
pub struct State<'r, T: Send + Sync + 'static>(&'r T);
impl<'r, T: Send + Sync + 'static> State<'r, T> {
    pub fn inner(&self) -> &'r T {
        self.0
    }
}
impl<T: Send + Sync + 'static> Deref for State<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        self.0
    }
}
pub struct Paths;
impl Paths {
    pub fn app_local_data_dir(&self) -> Result<PathBuf> {
        Ok(PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
            .join("kr.or.auc.andomi.spike-s1s2"))
    }
}
pub trait Manager {
    fn app_handle(&self) -> &AppHandle;
    fn manage<T: Send + Sync + 'static>(&self, value: T) {
        let map = &self.app_handle().0.state;
        map.lock()
            .unwrap()
            .insert(TypeId::of::<T>(), Box::leak(Box::new(value)));
    }
    fn try_state<T: Send + Sync + 'static>(&self) -> Option<State<'_, T>> {
        let map = self.app_handle().0.state.lock().unwrap();
        let value: &'static (dyn Any + Send + Sync) = *map.get(&TypeId::of::<T>())?;
        value.downcast_ref().map(State)
    }
    fn state<T: Send + Sync + 'static>(&self) -> State<'_, T> {
        self.try_state().expect("unmanaged state")
    }
    fn get_webview_window(&self, label: &str) -> Option<WebviewWindow> {
        Some(WebviewWindow::fake(self.app_handle(), label))
    }
    fn path(&self) -> Paths {
        Paths
    }
}
impl Manager for AppHandle {
    fn app_handle(&self) -> &AppHandle {
        self
    }
}
pub struct EventTarget(String);
impl EventTarget {
    pub fn webview_window(label: impl Into<String>) -> Self {
        Self(label.into())
    }
}
pub trait Emitter: Manager {
    fn emit_to(&self, to: EventTarget, name: &str, payload: impl serde::Serialize) -> Result<()> {
        println!(
            "{}",
            serde_json::json!({"event":name,"to":to.0,"payload":payload})
        );
        Ok(())
    }
}
impl Emitter for AppHandle {}
pub struct Monitor;
pub struct CloseApi;
impl CloseApi {
    pub fn prevent_close(&self) {}
}
pub enum WindowEvent {
    CloseRequested { api: CloseApi },
    Destroyed,
}
#[derive(Clone)]
pub struct WebviewWindow {
    app: AppHandle,
    label: String,
}
impl WebviewWindow {
    pub fn fake(app: &AppHandle, label: &str) -> Self {
        Self {
            app: app.clone(),
            label: label.into(),
        }
    }
    pub fn label(&self) -> &str {
        &self.label
    }
    pub fn url(&self) -> Result<Url> {
        Ok(Url::parse(&format!("http://tauri.localhost/{}.html", self.label)).unwrap())
    }
    pub fn current_monitor(&self) -> Result<Option<Monitor>> {
        Ok(None)
    }
    pub fn primary_monitor(&self) -> Result<Option<Monitor>> {
        Ok(None)
    }
    pub fn unminimize(&self) -> Result<()> {
        Ok(())
    }
    pub fn show(&self) -> Result<()> {
        Ok(())
    }
    pub fn set_focus(&self) -> Result<()> {
        Ok(())
    }
    pub fn maximize(&self) -> Result<()> {
        Ok(())
    }
    pub fn center(&self) -> Result<()> {
        Ok(())
    }
    pub fn destroy(&self) -> Result<()> {
        Ok(())
    }
    pub fn on_window_event(&self, _: impl Fn(&WindowEvent) + Send + 'static) {}
}
impl Manager for WebviewWindow {
    fn app_handle(&self) -> &AppHandle {
        &self.app
    }
}
pub enum WebviewUrl {
    App(PathBuf),
}
pub struct WebviewWindowBuilder(WebviewWindow);
impl WebviewWindowBuilder {
    pub fn new(app: &AppHandle, label: &str, _: WebviewUrl) -> Self {
        Self(WebviewWindow::fake(app, label))
    }
    pub fn title(self, _: &str) -> Self {
        self
    }
    pub fn inner_size(self, _: f64, _: f64) -> Self {
        self
    }
    pub fn min_inner_size(self, _: f64, _: f64) -> Self {
        self
    }
    pub fn visible(self, _: bool) -> Self {
        self
    }
    pub fn initialization_script(self, _: impl Into<String>) -> Self {
        self
    }
    pub fn initialization_script_for_all_frames(self, _: impl Into<String>) -> Self {
        self
    }
    pub fn on_navigation(self, _: impl Fn(&Url) -> bool + 'static) -> Self {
        self
    }
    pub fn disable_drag_drop_handler(self) -> Self {
        self
    }
    pub fn build(self) -> Result<WebviewWindow> {
        Ok(self.0)
    }
}
pub mod async_runtime {
    pub fn spawn_blocking<R: Send + 'static>(
        f: impl FnOnce() -> R + Send + 'static,
    ) -> tokio::task::JoinHandle<R> {
        tokio::task::spawn_blocking(f)
    }
}
