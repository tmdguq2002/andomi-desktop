// Release builds must not open a console window next to the pet.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Core skeleton. Window management, HitTester, JobQueue and IPC arrive in
//! BE-11/BE-12/BE-15; the S1/S2 spike lives in `spikes/s1s2`.

/// Build channel (`dev` | `local-test` | `store`), fixed at compile time (§11.2).
pub fn channel() -> &'static str {
    option_env!("ANDOMI_CHANNEL").unwrap_or("dev")
}

#[tauri::command]
fn app_info() -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "channel": channel(),
        "api": andomi_api::JOB_API,
    })
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_info])
        .run(tauri::generate_context!())
        .expect("error while running andomi");
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_channel_is_known() {
        assert!(["dev", "local-test", "store"].contains(&super::channel()));
    }
}
