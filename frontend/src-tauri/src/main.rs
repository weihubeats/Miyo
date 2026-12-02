//! Miyo Tauri 2 应用入口：装配 miyo-tauri 插件（数据库初始化 + 全部 Command）。
//!
//! 原生菜单仅 macOS：应用菜单「About Miyo」（点击后向 WebView 广播
//! `miyo://about` 事件以打开自定义关于弹窗）/「Hide Miyo」/「Quit Miyo」，
//! 另保留 Edit / View / Window 标准菜单（撤消/重做/剪切/复制/粘贴/全屏/最小化等）。
//! Windows 下隐藏原生装饰（标题栏 + 菜单栏），由前端自绘顶栏 + WindowControls 承担。
//!
//! ## Windows 黑屏兜底（issue #192）
//!
//! 后端起来、窗口显示，但前端一个像素都画不出来时，用户只能看到窗口底色。
//! 常见三因：系统只有 IE 内核（WebView2 运行时未装/被策略禁用）、旧版显卡驱动上
//! WebView2 的 GPU 合成挂掉、以及**渲染进程活着但合成器输出永不呈现**
//! （Server 版 + 虚拟机实测）。按序给出可操作的出口——二进制上不能弹网页弹窗，
//! 这里只做「不让用户干瞪眼」的最小干预：
//! 1. 启动时探测注册表里的 WebView2 运行时，缺失即以原生错误框告知；
//! 2. 页面加载完成 8 秒仍未收到前端 `miyo:frontend-ready` 时，弹原生框给出
//!    「安装 WebView2 / 关闭硬件加速 / 日志目录」三条可操作指引（不自动重载——
//!    窗口里可能已有用户数据在途，重载有副作用）；
//! 3. **就绪了也不算画出来了**：渲染会话监控 + 心跳停滞检测（见 [`shell_guard`]）。
//!
//! 第四轮（v0.0.69 之后的用户实测）：窗口、`frontend ready`、rAF 心跳全都正常，
//! 但窗口里只有左上角品牌角标——那是 `App.vue` 在 `route.matched` 为空时才渲染的
//! 悬浮元素，说明 **Vue 挂载成功、首屏路由组件却从未解析出来**。页面本来就没有
//! 内容可画，前三层兜底全部命中不了。对应收口在 `frontend/src/main.ts` 的首屏
//! 自检：预取首屏 chunk → 路由失败/超时先自动重载一次 → 仍失败则盖诊断卡片，
//! 并经 `report_startup_failure` 把原因写进 `miyo.log` + `startup-failure-*.txt`，
//! 同时弹原生框（页面画不出来时它仍可见）并补上原生标题栏（让窗口能拖动）。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(target_os = "macos")]
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

use tauri::{Emitter, Listener, Manager};

mod shell_guard;

const ABOUT_EVENT: &str = "miyo://about";

/// 前端首帧就绪事件（`main.ts` 挂载成功后广播）。
const FRONTEND_READY_EVENT: &str = "miyo:frontend-ready";

/// 页面加载完成后等待前端就绪的上限：超过即认为前端没渲染出来。
const FRONTEND_READY_TIMEOUT_SECS: u64 = 8;

/// 前端是否已就绪（`miyo:frontend-ready` 到达后置 true）。
static FRONTEND_READY: AtomicBool = AtomicBool::new(false);

/// 当前主窗口是否启用了安全字体回退（issue #192）。
static SAFE_FONTS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// 查询当前主窗口是否已启用安全字体回退。
pub(crate) fn is_safe_fonts_active() -> bool {
    SAFE_FONTS_ACTIVE.load(Ordering::SeqCst)
}

/// Windows Server（含 2016/14393）及 Win10 < 1809（17763）的旧版 DirectWrite
/// 在 Edge WebView2 下对内置 woff2 自定义字体 / 非 Windows 回退族做字形整形时，
/// 可能引发渲染主线程 100% 死循环（issue #192 实测：`MIYO_DIAG_STARTUP=no-fonts` 恢复）。
#[allow(dead_code)]
fn should_use_safe_fonts_default(is_server: bool, os_major: u32, os_build: u32) -> bool {
    is_server || os_major < 10 || (os_major == 10 && os_build < 17763)
}

#[cfg(target_os = "macos")]
fn build_menu(app: &tauri::App) -> tauri::Result<Menu<tauri::Wry>> {
    let about = MenuItem::with_id(app, "about", "About Miyo", true, None::<&str>)?;
    let app_menu = Submenu::with_items(
        app,
        "Miyo",
        true,
        &[
            &about,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some("Hide Miyo"))?,
            &PredefinedMenuItem::hide_others(app, Some("Hide Others"))?,
            &PredefinedMenuItem::show_all(app, Some("Show All"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::quit(app, Some("Quit Miyo"))?,
        ],
    )?;

    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, Some("Undo"))?,
            &PredefinedMenuItem::redo(app, Some("Redo"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some("Cut"))?,
            &PredefinedMenuItem::copy(app, Some("Copy"))?,
            &PredefinedMenuItem::paste(app, Some("Paste"))?,
            &PredefinedMenuItem::select_all(app, Some("Select All"))?,
        ],
    )?;

    let view_menu = {
        let fullscreen = PredefinedMenuItem::fullscreen(app, Some("Toggle Full Screen"))?;
        #[cfg(debug_assertions)]
        {
            let devtools = MenuItem::with_id(
                app,
                "toggle-devtools",
                "Toggle Developer Tools",
                true,
                Some("CmdOrCtrl+Alt+I"),
            )?;
            Submenu::with_items(app, "View", true, &[&fullscreen, &devtools])?
        }
        #[cfg(not(debug_assertions))]
        {
            Submenu::with_items(app, "View", true, &[&fullscreen])?
        }
    };

    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, Some("Minimize"))?,
            &PredefinedMenuItem::close_window(app, Some("Close Window"))?,
        ],
    )?;

    Menu::with_items(app, &[&app_menu, &edit_menu, &view_menu, &window_menu])
}

#[cfg(target_os = "windows")]
mod windows_compat {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};

    /// Windows 兼容配置：识别旧系统 / Server / RDP 场景，按需回退软件合成与安全窗口样式。
    pub struct CompatProfile {
        pub os_major: u32,
        pub os_minor: u32,
        pub os_build: u32,
        pub is_server: bool,
        pub is_rdp: bool,
        pub software_webview: bool,
        pub safe_fonts: bool,
        pub native_decorations: bool,
    }

    fn parse_bool_env(key: &str) -> Option<bool> {
        let val = std::env::var(key).ok()?;
        match val.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        }
    }

    pub fn detect() -> CompatProfile {
        let ver = windows_version::OsVersion::current();
        let is_server = windows_version::is_server();
        // 远程桌面会话常走虚拟显示驱动，DirectComposition / D3D11 合成易黑屏。
        let is_rdp = unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 };
        // Server（含 2016/14393）、Win10 < 1809（17763）或 RDP 默认启用软件渲染兜底，
        // 规避旧系统/虚拟显卡上 WebView2 GPU 合成或 DirectComposition 导致全黑。
        let legacy_or_virtual =
            is_server || ver.major < 10 || (ver.major == 10 && ver.build < 17763) || is_rdp;
        let software_webview = parse_bool_env("MIYO_WEBVIEW_SOFTWARE").unwrap_or(legacy_or_virtual);
        let safe_fonts = parse_bool_env("MIYO_WEBVIEW_SAFE_FONTS").unwrap_or_else(|| {
            super::should_use_safe_fonts_default(is_server, ver.major, ver.build)
        });
        let native_decorations = parse_bool_env("MIYO_NATIVE_DECORATIONS").unwrap_or(false);

        CompatProfile {
            os_major: ver.major,
            os_minor: ver.minor,
            os_build: ver.build,
            is_server,
            is_rdp,
            software_webview,
            safe_fonts,
            native_decorations,
        }
    }
}

/// Windows：系统缺 WebView2 运行时（只有 IE 内核）时，前端必然画不出来。
/// 启动时先探一次注册表，缺失直接给原生错误框——比让用户对着黑窗猜有用。
#[cfg(target_os = "windows")]
fn warn_if_webview2_missing() {
    // tauri::webview_version() 走已安装的运行时；取不到版本即视为缺失/不可用
    if let Ok(version) = tauri::webview_version() {
        tracing::info!(webview_version = %version, "webview runtime detected");
        return;
    }
    tracing::error!("WebView2 runtime not detected; the window will stay blank");
    let msg = "未检测到 Microsoft Edge WebView2 运行时，界面无法绘制（窗口会一片空白/黑屏）。\n\n\
               请安装「Microsoft Edge WebView2 Runtime」常青版后重新打开 Miyo：\n\
               https://developer.microsoft.com/microsoft-edge/webview2/\n\n\
               安装过程中企业策略可能拦截 WebView2 安装（Windows Server 场景常见），\
               需要管理员在组策略中允许后重试。";
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Miyo 缺少 WebView2 运行时")
        .set_description(msg)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// 首帧看门狗：页面加载完成 8 秒后仍没有 `miyo:frontend-ready`，说明前端没渲染出来。
/// 给原生错误框（带日志路径与三条可操作建议），并写日志——这类问题用户往往
/// 连「设置」都点不到，日志路径必须由程序自己告诉用户。
fn spawn_first_frame_watchdog(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(FRONTEND_READY_TIMEOUT_SECS));
        if FRONTEND_READY.load(Ordering::SeqCst) {
            return;
        }
        // 前端已经自报启动失败（首屏视图没渲染出来）：它自己的原生框里带真实原因，
        // 这里再弹一条「加载超时」只会让用户看到两个框、信息更少。
        if miyo_tauri::commands::startup_failure_reported() {
            tracing::warn!("frontend startup failure already reported, watchdog skipped");
            return;
        }
        let log_dir = miyo_storage::db::log_dir();
        tracing::error!(
            log_dir = %log_dir.display(),
            "frontend did not report ready within {}s (blank window)",
            FRONTEND_READY_TIMEOUT_SECS
        );
        let msg = format!(
            "界面在 {} 秒内没有完成加载，窗口可能是空白/黑屏。\n\n\
             1) 安装或修复 Microsoft Edge WebView2 Runtime：\n\
             https://developer.microsoft.com/microsoft-edge/webview2/\n\
             2) 若系统较旧或使用远程桌面/虚拟显卡，可尝试关闭硬件加速：\n\
             创建名为 MIYO_WEBVIEW_SOFTWARE 的环境变量，值设为 1，然后重新打开 Miyo。\n\
             3) 仍无法使用请把以下目录里的日志发给开发者：\n\n{}\n\n\
             窗口不会退出，可能仍可继续操作。",
            FRONTEND_READY_TIMEOUT_SECS,
            log_dir.display()
        );
        let _ = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("Miyo 界面加载超时")
            .set_description(&msg)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
        let _ = app.emit("miyo://frontend-timeout", ());
    });
}

/// 无界面导出数据库：`Miyo.exe --miyo-export-db=<路径>`。
///
/// 黑屏时窗口点不到任何按钮，这是唯一「把数据救出来」的出口。导出后在原生框里
/// 告知成功/失败与路径（Release 包没有控制台，日志文件用户也可能找不到）。
fn export_db_if_requested(app: &tauri::AppHandle) {
    let Some(dest) = parse_export_db_arg() else {
        return;
    };
    let outcome = match app.try_state::<miyo_tauri::state::AppState>() {
        Some(state) => {
            miyo_tauri::commands::export_database_without_ui(&state.db, std::path::Path::new(&dest))
        }
        None => Err(miyo_tauri::CommandError::with_code(
            miyo_tauri::error::CommandErrorCode::Internal,
            "数据库未初始化".to_string(),
        )),
    };
    match &outcome {
        Ok(()) => tracing::info!(dest = %dest, "database exported without UI"),
        Err(err) => tracing::error!(dest = %dest, error = %err, "database export failed"),
    }
    let (level, title, msg) = match &outcome {
        Ok(()) => (
            rfd::MessageLevel::Info,
            "数据导出完成",
            format!("已将当前数据导出到：\n{dest}\n\n现在可以关闭 Miyo。"),
        ),
        Err(err) => (
            rfd::MessageLevel::Error,
            "数据导出失败",
            format!("导出到 {dest} 失败：\n{err}"),
        ),
    };
    let _ = rfd::MessageDialog::new()
        .set_level(level)
        .set_title(title)
        .set_description(&msg)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

/// 解析 `--miyo-export-db=<路径>`（同时接受 `--miyo-export-db <路径>`）。
fn parse_export_db_arg() -> Option<String> {
    const FLAG: &str = "--miyo-export-db";
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix(FLAG) {
            let value = value.strip_prefix('=').unwrap_or(value);
            if !value.is_empty() {
                return Some(value.to_string());
            }
            // 空格分隔形式：取下一个参数
            if let Some(next) = args.next() {
                if !next.is_empty() {
                    return Some(next);
                }
            }
        }
    }
    None
}

/// 按平台兼容策略与恢复覆盖构建 `main` 窗口（初次启动与 `shell_guard` 重建共用）。
///
/// `force_safe_fonts` / `force_software` 用于运行期自动恢复，只允许单向加强，
/// 不覆盖用户在 `windows_compat` 中本就启用的保护。
pub(crate) fn build_main_window(
    app: &tauri::AppHandle,
    force_safe_fonts: bool,
    force_software: bool,
    recovery_dir: Option<&str>,
) -> tauri::Result<Option<tauri::WebviewWindow>> {
    let Some(mut main_config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .cloned()
    else {
        return Ok(None);
    };

    let webview_ver = tauri::webview_version().unwrap_or_else(|err| format!("unavailable: {err}"));
    let diag_startup = std::env::var("MIYO_DIAG_STARTUP")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty());

    if diag_startup.as_deref() == Some("plain-html") {
        main_config.url = tauri::WebviewUrl::App("diag-plain.html".into());
    }
    #[allow(unused_mut)]
    let mut builder = tauri::WebviewWindowBuilder::from_config(app, &main_config)?;
    if let Some(mode) = &diag_startup {
        let encoded = serde_json::to_string(mode).unwrap_or_else(|_| "\"\"".to_string());
        builder =
            builder.initialization_script(format!("window.__MIYO_DIAG_STARTUP__ = {encoded};"));
        miyo_tauri::commands::record_startup_stage(&format!("shell:diag-mode={mode}"));
    }

    #[cfg(target_os = "windows")]
    {
        let compat = windows_compat::detect();
        let safe_fonts = force_safe_fonts || compat.safe_fonts;
        let software_webview = force_software || compat.software_webview;
        SAFE_FONTS_ACTIVE.store(safe_fonts, Ordering::SeqCst);
        if safe_fonts {
            builder = builder.initialization_script("window.__MIYO_SAFE_FONTS__ = true;");
            miyo_tauri::commands::record_startup_stage("shell:safe-fonts");
        }
        let extra_args = std::env::var("MIYO_WEBVIEW_ARGS")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty());
        tracing::info!(
            os = %format!("{}.{}.{}", compat.os_major, compat.os_minor, compat.os_build),
            is_server = compat.is_server,
            is_rdp = compat.is_rdp,
            software_webview = software_webview,
            safe_fonts = safe_fonts,
            native_decorations = compat.native_decorations,
            diag_startup = ?diag_startup,
            extra_webview_args = ?extra_args,
            recovery_dir = ?recovery_dir,
            webview_version = %webview_ver,
            "windows main window compat profile"
        );
        builder = builder.decorations(compat.native_decorations);
        if software_webview || extra_args.is_some() || recovery_dir.is_some() {
            // wry 一旦覆写 additional_browser_args 就必须自带默认 disable-features；
            // 且不同浏览器参数的 WebView2 实例不能共用同一 data_directory（否则创建失败）。
            let mut args = if software_webview {
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --disable-gpu-compositing".to_string()
            } else {
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection".to_string()
            };
            if let Some(extra) = &extra_args {
                args.push(' ');
                args.push_str(extra);
            }
            builder = builder.additional_browser_args(&args);
            if software_webview {
                builder = builder.shadow(false);
            }
            let dir_name = recovery_dir.unwrap_or(if extra_args.is_some() {
                "webview2-diag"
            } else {
                "webview2-software"
            });
            if let Ok(local_dir) = app.path().app_local_data_dir() {
                builder = builder.data_directory(local_dir.join(dir_name));
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (force_safe_fonts, force_software, recovery_dir);
        tracing::info!(
            webview_version = %webview_ver,
            diag_startup = ?diag_startup,
            "main window startup"
        );
    }

    let win = builder.build()?;
    Ok(Some(win))
}

fn main() {
    // 排除 VISIBLE 与 DECORATIONS：由 main.rs 显式控制装饰与展示时机，
    // 防止异常退出残存 visible:false 或旧版 decorated:true 覆写启动状态。
    let window_state_flags = tauri_plugin_window_state::StateFlags::all().difference(
        tauri_plugin_window_state::StateFlags::VISIBLE
            | tauri_plugin_window_state::StateFlags::DECORATIONS,
    );

    tauri::Builder::default()
        .plugin(miyo_tauri::plugin::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(window_state_flags)
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // 前端就绪信号（main.ts 挂载后广播）：看门狗据此判定「真的画出来了没有」
            app.listen_any(FRONTEND_READY_EVENT, |_event| {
                FRONTEND_READY.store(true, Ordering::SeqCst);
                miyo_tauri::commands::record_startup_stage("shell:frontend-ready");
                tracing::info!("frontend ready");
            });
            // 原生菜单仅 macOS：Windows/Linux 下菜单栏渲染在标题栏里，
            // 与应用自绘顶栏割裂；Windows 走无边框窗口 + 前端 WindowControls。
            #[cfg(target_os = "macos")]
            app.set_menu(build_menu(app)?)?;

            #[cfg(target_os = "windows")]
            warn_if_webview2_missing();

            // tauri.conf.json 中 main 设为 create: false，统一在 setup 内按平台兼容策略构建：
            // 避免先建窗再改 decorations 触发的二次样式切换，也便于按系统环境注入 WebView2 启动参数。
            if let Some(win) = build_main_window(app.handle(), false, false, None)? {
                if win.is_minimized().unwrap_or(false) {
                    let _ = win.unminimize();
                }
                spawn_first_frame_watchdog(app.handle().clone());
                // 渲染活性守卫：就绪事件按时到达也不代表画面在刷新（issue #192 复盘）
                shell_guard::install(app.handle());
                // 窗口以 visible:false 创建：装饰与状态恢复完成后再显示，
                // 避免 Windows 启动时闪现原生标题栏。
                let _ = win.show();
                let _ = win.set_focus();
            }
            Ok(())
        })
        .on_page_load(|webview, payload| {
            // 前端就绪由 main.ts 广播；每次重新加载前先复位
            if webview.label() == "main" {
                let phase = match payload.event() {
                    tauri::webview::PageLoadEvent::Started => "started",
                    tauri::webview::PageLoadEvent::Finished => "finished",
                };
                if phase == "started" {
                    FRONTEND_READY.store(false, Ordering::SeqCst);
                }
                miyo_tauri::commands::record_startup_stage(&format!("shell:page-{phase}"));
                tracing::info!(phase, url = %payload.url(), "main webview page load");
            }
        })
        .on_menu_event(|app, event| {
            if event.id().0 == "about" {
                let _ = app.emit(ABOUT_EVENT, ());
            } else if event.id().0 == "toggle-devtools" {
                if let Some(window) = app.get_webview_window("main") {
                    if window.is_devtools_open() {
                        window.close_devtools();
                    } else {
                        window.open_devtools();
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Miyo")
        .run(|app, event| {
            // 无界面导出（issue #192）：窗口点不动时仍能把数据捞出来。
            // 放在 Ready 之后：此时插件 setup 已完成、数据库已初始化并跑完迁移。
            if matches!(event, tauri::RunEvent::Ready) {
                export_db_if_requested(app);
            }
            // 应用退出：停 Agent 控制面——先取消全部在途异步运行（给后台任务
            // 落库窗口），再清端口文件（避免残留失效的 agent-port）。
            // 同时清理 Java Attach：尽力 agent.stop（停目标 JVM 内 IPC 服务 +
            // 清 infoFile）并移除全部会话；目标 JVM 本身不受影响。
            if let tauri::RunEvent::ExitRequested { api, .. } = &event {
                // 渲染守卫重建主窗时会先销毁旧窗：主窗是唯一窗口时这会触发
                // 「无窗口 → 退出」，重建还没完成应用就先退了。此时拦下退出，
                // 也不要执行下面的关停清理（那是真正的退出才该做的事）。
                if shell_guard::is_rebuilding_window() {
                    api.prevent_exit();
                    return;
                }
                tauri::async_runtime::block_on(miyo_tauri::commands::agent::shutdown_on_exit(app));
                tauri::async_runtime::block_on(
                    miyo_tauri::commands::java_attach::shutdown_attach_on_exit(app),
                );
                // 常驻插件 sidecar：进程组全量终止（防残留）。
                // run 闭包非 async：经 block_on 驱动；try_state 需要 Manager trait。
                tauri::async_runtime::block_on(async {
                    if let Some(state) = app.try_state::<miyo_tauri::state::AppState>() {
                        state.sidecar.shutdown_all().await;
                    }
                });
                // 统一 TaskManager：在途任务全量取消（WS/SSE/gRPC/AI/压测/场景/
                // Mock 等此前不在退出清理内的类别自此全覆盖）。
                if let Some(state) = app.try_state::<miyo_tauri::state::AppState>() {
                    state.tasks.shutdown_all();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::should_use_safe_fonts_default;

    #[test]
    fn safe_fonts_enabled_on_server_and_legacy_windows() {
        // Windows Server 2016 (10.0.14393)
        assert!(should_use_safe_fonts_default(true, 10, 14393));
        // Windows Server 2019/2022
        assert!(should_use_safe_fonts_default(true, 10, 17763));
        assert!(should_use_safe_fonts_default(true, 10, 20348));
        // Win7 / Win8 / Win10 < 1809
        assert!(should_use_safe_fonts_default(false, 6, 7601));
        assert!(should_use_safe_fonts_default(false, 10, 14393));
        assert!(should_use_safe_fonts_default(false, 10, 17134));
    }

    #[test]
    fn safe_fonts_disabled_on_modern_desktop_windows() {
        // Win10 1809+ & Win11
        assert!(!should_use_safe_fonts_default(false, 10, 17763));
        assert!(!should_use_safe_fonts_default(false, 10, 19045));
        assert!(!should_use_safe_fonts_default(false, 10, 22631));
    }
}
