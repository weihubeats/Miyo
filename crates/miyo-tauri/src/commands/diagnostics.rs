//! 渲染活性与无界面兜底（issue #192）。
//!
//! Windows Server + 虚拟机上出现过「页面加载完成、`frontend ready` 已上报、
//! 窗口却一个像素都不刷」的案例：WebView2 渲染进程活着（CPU 近 0），
//! 页面输出写到一块永不呈现的表面上。此时：
//!
//! - 8 秒首帧看门狗**不会**触发（就绪事件准时到了），旧兜底完全失效；
//! - 用户连「设置 → 日志」都点不到，只能干瞪眼。
//!
//! 本模块提供两个能力：
//! 1. [`render_heartbeat`]：前端在 `requestAnimationFrame` 里周期性调用，
//!    壳侧据此判断「画面是否还在刷新」（计数停滞 = 画面冻结）；
//! 2. [`export_database_without_ui`]：进程内直接把当前库复制/导出到指定路径，
//!    供 `--miyo-export-db=<路径>` 使用——窗口点不动时仍能把数据救出来。

use crate::error::{CommandError, CommandErrorCode, CommandResult};

/// 前端渲染心跳计数（单调递增，主线程 rAF 驱动）。
///
/// 只在壳侧（`frontend/src-tauri`）与前端之间有意义：壳侧定时读取并与上次比较，
/// 数值不变即说明 `requestAnimationFrame` 停了——典型的「合成挂死」。
static RENDER_HEARTBEAT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 前端启动阶段面包屑（issue #192）。
///
/// 仅在启动阶段记录有限几个里程碑（如 `app-mounted` → `router-before-each` →
/// `router-after-each` → `projectlist-setup` → `projectlist-mounted`），供
/// `RENDER_PROCESS_UNRESPONSIVE` 或看门狗触发时输出「最后一步到达哪里」。
static STARTUP_STAGES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

const MAX_STARTUP_STAGES: usize = 32;

/// 记录一条启动阶段里程碑（线程安全，上限 32 条防增长）。
pub fn record_startup_stage(stage: &str) {
    let trimmed = stage.trim();
    if trimmed.is_empty() {
        return;
    }
    let stamp = chrono::Local::now().format("%H:%M:%S%.3f").to_string();
    if let Ok(mut list) = STARTUP_STAGES.lock() {
        if list.len() >= MAX_STARTUP_STAGES {
            list.remove(0);
        }
        list.push((stamp, trimmed.chars().take(120).collect()));
    }
}

/// 格式化已到达的启动阶段面包屑，供诊断报告正文使用。
pub fn startup_stage_summary() -> String {
    let list = match STARTUP_STAGES.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => return "（无法读取启动阶段锁）".to_string(),
    };
    if list.is_empty() {
        return "（尚未记录任何前端启动阶段）".to_string();
    }
    list.into_iter()
        .map(|(ts, stage)| format!("  - [{ts}] {stage}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 前端上报当前到达的启动阶段（用于定位主线程卡死前最后执行的步骤）。
#[tauri::command(rename_all = "camelCase")]
pub async fn report_startup_stage(stage: String) -> CommandResult<()> {
    record_startup_stage(&stage);
    tracing::info!(stage = %stage, "startup stage");
    Ok(())
}

/// 前端调用一次心跳（`requestAnimationFrame` 回调里调用）。
#[tauri::command(rename_all = "camelCase")]
pub async fn render_heartbeat() -> CommandResult<()> {
    RENDER_HEARTBEAT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// 读取当前心跳计数（壳侧轮询用，非 Command）。
pub fn render_heartbeat_count() -> u64 {
    RENDER_HEARTBEAT.load(std::sync::atomic::Ordering::Relaxed)
}

/// 无界面导出数据库：把当前 sqlite 库文件复制到 `dest`。
///
/// 供 `--miyo-export-db=<路径>` 启动参数使用：窗口画不出来时，用户仍可
/// 通过命令行把数据捞出来（避免「黑屏 = 数据变砖」）。
///
/// 走 `VACUUM INTO` 而非直接复制文件：WAL 中未 checkpoint 的已提交事务
/// 也会被带上，得到的是首尾一致的单文件快照。目标已存在时覆盖。
pub fn export_database_without_ui(
    db: &sqlx::SqlitePool,
    dest: &std::path::Path,
) -> CommandResult<()> {
    if dest.as_os_str().is_empty() {
        return Err(CommandError::validation("导出路径不能为空"));
    }
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                CommandError::with_code(
                    CommandErrorCode::Io,
                    format!("创建导出目录失败（{}）：{e}", parent.display()),
                )
            })?;
        }
    }
    let dest = dest.to_string_lossy().to_string();
    // VACUUM INTO 不接受已存在的目标文件，先删再导。
    if std::path::Path::new(&dest).exists() {
        std::fs::remove_file(&dest).map_err(|e| {
            CommandError::with_code(
                CommandErrorCode::Io,
                format!("覆盖已有导出文件失败（{dest}）：{e}"),
            )
        })?;
    }
    tauri::async_runtime::block_on(async {
        // 路径作为绑定参数传入，避免拼接 SQL 时的引号转义问题。
        sqlx::query("VACUUM INTO ?")
            .bind(&dest)
            .execute(db)
            .await
            .map_err(|e| {
                CommandError::with_code(
                    CommandErrorCode::Io,
                    format!("导出数据库失败（{dest}）：{e}"),
                )
            })
            .map(|_| ())
    })
}

/// 把一段诊断摘要追加写进日志目录（黑屏时用户拿不到 UI，只能靠文件）。
///
/// 文件名固定 `blank-screen-<本地时间>.txt`，不参与日志清理（不是 `miyo.log.*` 前缀），
/// 用户可直接把整个文件发出来。
pub fn write_blank_screen_report(body: &str) -> Option<std::path::PathBuf> {
    write_diagnostic_report("blank-screen", body)
}

/// 诊断文件落盘（`<prefix>-<本地时间>.txt`，日志目录）。
///
/// 不参与日志滚动清理：用户点不动界面时，这是唯一能带出来的证据。
/// 诊断文件的落盘目录（日志目录）。崩溃取证等模块与诊断文件共用同一位置，
/// 用户只需要交一个目录。
pub fn diagnostics_log_dir() -> std::path::PathBuf {
    miyo_storage::db::log_dir()
}

/// 诊断文件落盘（`<prefix>-<本地时间>.txt`，日志目录）。
///
/// 不参与日志滚动清理：用户点不动界面时，这是唯一能带出来的证据。
pub fn write_diagnostic_report(prefix: &str, body: &str) -> Option<std::path::PathBuf> {
    let dir = miyo_storage::db::log_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("{prefix}-{stamp}.txt"));
    std::fs::write(&path, body).ok()?;
    Some(path)
}

/// 本次进程是否已就启动失败弹过原生框（避免重试循环里反复弹）。
static STARTUP_FAILURE_NOTIFIED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 前端是否已就启动失败做过上报（供壳侧首帧看门狗让位，避免重复弹框）。
static STARTUP_FAILURE_REPORTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 前端是否已上报过启动失败。
pub fn startup_failure_reported() -> bool {
    STARTUP_FAILURE_REPORTED.load(std::sync::atomic::Ordering::SeqCst)
}

/// 前端 `console.error` 转发（Release 包没有 DevTools，日志是唯一线索）。
///
/// 只写 `miyo.log`：不落诊断文件、不弹框——普通前端错误量不可控，弹框会把用户
/// 正常使用打断。真正「界面没渲染出来」的故障走 [`report_startup_failure`]。
#[tauri::command(rename_all = "camelCase")]
pub async fn log_frontend_error(message: String) -> CommandResult<()> {
    tracing::error!(target: "miyo::frontend", message = %message, "frontend console error");
    Ok(())
}

/// 在页面里跑一段布局探针，把结果写进诊断文件（issue #192 第五轮）。
///
/// 「界面没画出来」时，日志能告诉我们的只有「哪一步报错」；页面的**实际 DOM 状态**
/// （首屏视图挂上了没有、进度条是否卡住、路由解析到哪）只有页面自己知道。这里用
/// `webview.eval` 注入一段无依赖脚本，把结果经 `console.error` 送回
/// [`log_frontend_error`]（`index.html` 的转发桥），保证与普通错误同一条通道落盘。
///
/// 同时立即把宿主侧已知阶段与进程快照写一份 `layout-probe-<时间>.txt`，
/// 避免 Renderer 主线程卡死导致 `eval` 没跑起来时目录里没有任何诊断文件。
#[tauri::command(rename_all = "camelCase")]
pub async fn probe_layout(app: tauri::AppHandle, reason: String) -> CommandResult<()> {
    use tauri::Manager;

    let Some(win) = app.get_webview_window("main") else {
        return Err(CommandError::validation("主窗口不存在，无法探测界面状态"));
    };
    let tag = format!("[miyo.probe] {reason}");
    let script = layout_probe_script(&tag);
    let eval_result = win.eval(&script);
    let eval_status = match &eval_result {
        Ok(()) => "injected".to_string(),
        Err(e) => format!("failed: {e}"),
    };
    let stages = startup_stage_summary();
    let evidence = crate::crash_guard::crash_evidence();
    let body = format!(
        "Miyo 布局探测摘要\n\
         ==================\n\
         时间: {time}\n\
         触发原因: {reason}\n\
         eval 注入结果: {eval_status}\n\n\
         已到达启动阶段:\n{stages}\n\n\
         跨进程取证:\n{evidence}\n\n\
         说明: 若页面主线程未卡死，随后会在 miyo.log.* 写入 [miyo.probe] 行。",
        time = chrono::Local::now().to_rfc3339(),
    );
    if let Some(path) = write_diagnostic_report("layout-probe", &body) {
        tracing::warn!(reason = %reason, path = %path.display(), "layout probe written");
    }
    eval_result.map_err(|e| {
        CommandError::with_code(CommandErrorCode::Io, format!("注入布局探针失败：{e}"))
    })?;
    tracing::warn!(reason = %reason, "layout probe injected");
    Ok(())
}

/// 布局探针脚本（ES5，不依赖任何框架，页面半挂载时也能跑）。
///
/// 输出一行 `[miyo.probe]` 前缀的 console.error，由 `index.html` 的转发桥送进
/// `miyo.log`。
pub fn layout_probe_script(tag: &str) -> String {
    // 注意：字符串会被拼进 JS 字面量，先转义反斜杠与引号。
    let tag = tag.replace('\\', "\\\\").replace('\'', "\\'");
    format!(
        r#"(function(){{
  var out = ['{tag}'];
  try {{
    var app = document.getElementById('app');
    var main = document.querySelector('.miyo-app');
    var bar = document.querySelector('.miyo-progress');
    var barFill = document.querySelector('.miyo-progress-bar');
    var visible = function (el) {{
      if (!el) return 'missing';
      var r = el.getBoundingClientRect();
      return Math.round(r.width) + 'x' + Math.round(r.height);
    }};
    out.push('url=' + location.href);
    out.push('readyState=' + document.readyState);
    out.push('#app children=' + (app ? app.childNodes.length : -1));
    out.push('.miyo-app children=' + (main ? main.childNodes.length : -1) + ' size=' + visible(main));
    out.push('progress=' + (bar ? ('visible ' + visible(bar)) : 'absent'));
    out.push('floating-brand=' + (document.querySelector('.app-brand') ? 'visible' : 'absent'));
    out.push('fallback-card=' + (document.getElementById('miyo-startup-fallback') ? 'shown' : 'none'));
    out.push('bar-text=' + (barFill ? (barFill.getAttribute('style') || 'no-style') : 'absent'));
    out.push('body-text-len=' + ((document.body.innerText || '').length));
    out.push('ua=' + navigator.userAgent);
    out.push('dpr=' + window.devicePixelRatio + ' viewport=' + window.innerWidth + 'x' + window.innerHeight);
  }} catch (e) {{
    out.push('probe error: ' + (e && e.message ? e.message : String(e)));
  }}
  var line = out.join(' | ');
  try {{ console.error(line); }} catch (e) {{}}
}})();"#
    )
}

/// 前端启动自检失败上报（issue #192 第四轮）。
///
/// 用户实测：窗口显示、`frontend ready` 准时到达、rAF 心跳照常，
/// 但**只有左上角品牌角标可见**。角标只在 `route.matched.length === 0` 时渲染，
/// 说明 Vue 挂载成功、路由首屏（懒加载 chunk）却始终没解析出来——页面本来就没有
/// 内容可画，任何「画面冻结」类兜底都不可能命中。
///
/// 前端把原因（chunk 加载失败 / 模块顶层抛错 / 路由报错）通过本命令送到壳侧：
/// 1. 写 `startup-failure-<时间>.txt`（含原因、平台、WebView 版本、日志目录）；
/// 2. 首次上报弹**原生**对话框——页面画不出来时 rfd 的 Win32 MessageBox 仍可见，
///    用户能把原因读出来 / 截图回传；
/// 3. 打开原生标题栏：无边框窗口在页面失效时连拖都拖不动，这一步让窗口至少可用。
#[tauri::command(rename_all = "camelCase")]
pub async fn report_startup_failure(app: tauri::AppHandle, reason: String) -> CommandResult<()> {
    use tauri::Manager;

    STARTUP_FAILURE_REPORTED.store(true, std::sync::atomic::Ordering::SeqCst);
    let log_dir = miyo_storage::db::log_dir();
    let webview = tauri::webview_version().unwrap_or_else(|e| format!("unavailable: {e}"));
    let app_version = app.package_info().version.to_string();
    tracing::error!(
        reason = %reason,
        app_version = %app_version,
        webview = %webview,
        log_dir = %log_dir.display(),
        "frontend reported a startup failure (blank window with no view)"
    );

    // 无边框窗口在页面失效时无法拖动：先补上原生标题栏，用户至少能移动/关闭。
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_decorations(true);
        // 先注入一次布局探针：页面 DOM 的真实状态（首屏挂上没有、进度条是否卡住）
        // 由页面自己回报，结果经 console.error 转发进 miyo.log。
        let _ = win.eval(layout_probe_script(&format!(
            "[miyo.probe] startup-failure reason={reason}"
        )));
    }

    // 跨进程崩溃取证（issue #192 第五轮）：渲染进程崩溃 / 非正常退出时，前端
    // 兜底自己也会消失，只有进程外的快照与异常记录能留下痕迹。
    let evidence = crate::crash_guard::crash_evidence();
    let stages = startup_stage_summary();

    let body = format!(
        "Miyo 启动自检失败诊断\n\
         ====================\n\
         时间: {time}\n\
         原因: {reason}\n\
         应用版本: {app_version}\n\
         平台: {os}/{arch}\n\
         WebView: {webview}\n\
         日志目录: {log_dir}\n\n\
         已到达启动阶段:\n{stages}\n\n\
         跨进程取证:\n{evidence}\n\n\
         说明: 前端已挂载但首屏视图没有渲染出来（窗口里通常只有左上角品牌角标）。\n\
         请把本文件与同目录下的 miyo.log.* 一起发给开发者。",
        time = chrono::Local::now().to_rfc3339(),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        log_dir = log_dir.display(),
    );
    let wrote = write_diagnostic_report("startup-failure", &body);
    if let Some(path) = &wrote {
        tracing::error!(path = %path.display(), "startup failure report written");
    }

    if STARTUP_FAILURE_NOTIFIED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Ok(());
    }

    let report_hint = match &wrote {
        Some(path) => format!("诊断文件：{}\n", path.display()),
        None => String::new(),
    };
    let msg = format!(
        "Miyo 界面没有渲染出来（窗口可能一片黑，只有左上角角标）。\n\n\
         原因：{reason}\n\n\
         {report_hint}日志目录：\n{}\n\n\
         已尝试恢复原生标题栏，窗口现在可以拖动。\n\
         请把上面目录里的 miyo.log.* 与诊断文件发给开发者。",
        log_dir.display()
    );
    // 对话框只在 Windows 上弹：rfd 在其它平台要求主线程，而本命令跑在异步
    // 运行时线程上——那里弹框会崩。日志与诊断文件两条路各平台都写。
    #[cfg(target_os = "windows")]
    {
        std::thread::spawn(move || {
            let _ = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Miyo 界面未能加载")
                .set_description(&msg)
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = &msg;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heartbeat_is_monotonic() {
        let before = render_heartbeat_count();
        tauri::async_runtime::block_on(render_heartbeat()).unwrap();
        assert!(render_heartbeat_count() > before);
    }

    #[test]
    fn layout_probe_script_is_self_contained_es5() {
        let script = layout_probe_script("[miyo.probe] test");
        // 单引号字面量、无模板串 / 箭头函数：页面半挂载（无 polyfill）时也能跑。
        assert!(script.contains("[miyo.probe] test"));
        assert!(script.contains("getElementById('app')"));
        assert!(!script.contains("=>"));
        assert!(!script.contains('`'));
    }

    #[test]
    fn layout_probe_escapes_tag_quotes() {
        let script = layout_probe_script("say 'hi' \\ now");
        assert!(script.contains("say \\'hi\\'"));
    }

    #[test]
    fn layout_probe_guards_missing_progress_bar() {
        let script = layout_probe_script("probe");
        assert!(script.contains("barFill ?"));
    }

    #[test]
    fn startup_stages_record_and_summarize() {
        record_startup_stage("test-stage-alpha");
        let summary = startup_stage_summary();
        assert!(summary.contains("test-stage-alpha"));
    }

    #[test]
    fn export_rejects_empty_path() {
        let pool = tauri::async_runtime::block_on(sqlx::SqlitePool::connect("sqlite::memory:"))
            .expect("memory db");
        let err = export_database_without_ui(&pool, std::path::Path::new("")).unwrap_err();
        assert!(err.to_string().contains("导出路径不能为空"));
    }

    /// `VACUUM INTO` 对 `:memory:` 库是空操作（不会落盘），因此用临时文件库验证。
    #[test]
    fn export_writes_consistent_snapshot_and_overwrites() {
        let dir = std::env::temp_dir().join(format!("miyo-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("source.db");
        let dest = dir.join("out").join("snapshot.db");

        let pool = tauri::async_runtime::block_on(async {
            let opts = sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&source)
                .create_if_missing(true);
            let pool = sqlx::SqlitePool::connect_with(opts).await.expect("file db");
            sqlx::query("CREATE TABLE t (v TEXT)")
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query("INSERT INTO t VALUES ('a')")
                .execute(&pool)
                .await
                .unwrap();
            pool
        });

        export_database_without_ui(&pool, &dest).unwrap();
        assert!(dest.exists(), "首次导出应生成文件");
        // 导出产物本身是完整的 sqlite 库：能独立打开并读出数据。
        let rows: (i64,) = tauri::async_runtime::block_on(async {
            let snap = sqlx::SqlitePool::connect(&format!("sqlite://{}", dest.display()))
                .await
                .expect("open snapshot");
            sqlx::query_as("SELECT COUNT(*) FROM t")
                .fetch_one(&snap)
                .await
                .expect("count rows")
        });
        assert_eq!(rows.0, 1, "导出的快照应包含数据行");

        // 二次导出覆盖同一路径（VACUUM INTO 自身不接受已存在目标）。
        export_database_without_ui(&pool, &dest).unwrap();
        assert!(dest.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
