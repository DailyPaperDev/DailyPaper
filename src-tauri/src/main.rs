// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    {
        let on_wsl = std::env::var_os("WSL_DISTRO_NAME").is_some()
            || std::fs::read_to_string("/proc/version")
                .map(|version| version.to_ascii_lowercase().contains("microsoft"))
                .unwrap_or(false);
        if on_wsl
            && std::env::var_os("GDK_BACKEND").is_none()
            && std::env::var_os("DISPLAY").is_some()
        {
            // WSLg 的 Wayland 合成器忽略客户端居中请求；XWayland 支持精确居中。
            // SAFETY: 程序启动入口，尚未创建其他线程。
            unsafe {
                std::env::set_var("GDK_BACKEND", "x11");
            }
        }
    }
    dailypaper_tauri_lib::run();
}
