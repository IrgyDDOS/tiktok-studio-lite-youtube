pub mod algorithm;
pub mod authenticode;
pub mod bridge_client;
pub mod engine_updater;
pub mod runtime_guard;
pub mod session_import;
pub mod win32_util;
pub mod zip_extract;

pub use bridge_client::SUPPORTED_RUNTIME_VERSIONS;

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Prevents Windows from spawning a blank console window when a GUI executable
/// invokes console tools such as powershell, tasklist, or taskkill.
pub fn hide_console_window(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
