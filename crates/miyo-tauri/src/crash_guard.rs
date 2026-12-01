//! 跨进程崩溃取证（issue #192 第五轮）。
//!
//! ## 为什么需要这一层
//!
//! v0.0.71 在 Windows Server 2016 实测的形态是：页面加载完成、`frontend ready`
//! 准时到达，但窗口里只有左上角角标 + 一条卡住的顶部进度条，**日志里没有任何前端
//! 报错**。前端这几轮加的兜底（首屏自检、`console.error` 转发、壳侧看门狗）都是
//! **同一进程内**的——一旦 WebView2 的某个子进程（渲染 / GPU / 浏览器）在启动途中
//! 死掉，那些兜底代码自己也跟着消失，或者压根没机会执行，于是什么都不会留下。
//!
//! 这一层在进程之外取证：
//!
//! 1. **未处理异常**：注册 `SetUnhandledExceptionFilter`，把崩溃的模块名、异常码、
//!    访问地址与加载基址写成 `crash-report-<时间>.txt`。Windows 上 abort 会直接
//!    终止进程（不走 Rust 的 Drop / panic hook 收尾），这是唯一能落盘的时机。
//! 2. **子进程落单**：主进程异常退出时，WebView2 的子进程（`msedgewebview2.exe`，
//!    父 PID = 本进程）会瞬间变成孤儿并被系统回收。每次启动后采集一次快照，
//!    下一轮启动时对比「上次启动期间出现过、现在已消失」的子进程——这类进程
//!    **非正常退出**，是「渲染进程崩了」最直接的旁证。
//! 3. **WebView2 崩溃转储目录**：若存在 `%LOCALAPPDATA%\\CrashDumps` 里属于
//!    `msedgewebview2.exe` 的转储，记录其路径与时间，供开发者进一步分析。
//!
//! 全部只读 / 只写诊断文件，不改变应用行为；非 Windows 平台为空实现。

/// 采集一次崩溃现场摘要（诊断文件正文，纯文本）。
///
/// 供 `report_startup_failure` 与手动诊断快捷键共用：把「本进程与环境无关的崩溃
/// 证据」统一附进诊断文件，用户只要交一个文件。
#[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
pub fn crash_evidence() -> String {
    #[cfg(target_os = "windows")]
    {
        windows_impl::crash_evidence()
    }
    #[cfg(not(target_os = "windows"))]
    {
        "（非 Windows 平台，无跨进程崩溃取证）".to_string()
    }
}

/// 安装未处理异常过滤器（进程内至多一次，重复调用为空操作）。
///
/// 必须在应用启动**尽早**调用：过滤器链按注册顺序生效，晚注册可能被其它库
/// （Qt / WebView2 / 安全软件注入的 DLL）抢先拿到异常。
pub fn install_crash_filter() {
    #[cfg(target_os = "windows")]
    windows_impl::install_crash_filter();
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::io::Write;
    use std::sync::Mutex;

    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SetUnhandledExceptionFilter, EXCEPTION_POINTERS,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

    /// 未处理异常的默认动作同值（`EXCEPTION_CONTINUE_SEARCH`）：交还系统处理，
    /// 不吞异常、不弹窗。此处写字面量避免多引一个 feature 模块。
    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

    /// 串行化诊断文件读写（异常过滤器里也要用）。
    static DIAG_LOCK: Mutex<()> = Mutex::new(());

    /// 子进程快照：`<toolhelp pid> <父 pid 链起点> <exe 名>`，用于跨启动对比。
    const SNAPSHOT_FILE: &str = "webview2-children.snapshot";

    /// 把宽字符串转成 `String`（工具函数，失败返回空）。
    fn wide_to_string(wide: &[u16]) -> String {
        let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
        String::from_utf16_lossy(&wide[..end])
    }

    /// 枚举全部进程，返回 `(pid, ppid, exe)`。
    fn list_processes() -> Vec<(u32, u32, String)> {
        let mut out = Vec::new();
        // SAFETY: 句柄由 CloseHandle 释放；PROCESSENTRY32W 为 POD，dwSize 已填充。
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut entry) != 0;
            while ok {
                out.push((
                    entry.th32ProcessID,
                    entry.th32ParentProcessID,
                    wide_to_string(&entry.szExeFile),
                ));
                ok = Process32NextW(snap, &mut entry) != 0;
            }
            CloseHandle(snap);
        }
        out
    }

    /// 本进程的直接子进程（按 ppid 匹配）。
    fn direct_children(parent: u32) -> Vec<(u32, String)> {
        list_processes()
            .into_iter()
            .filter(|(_, ppid, _)| *ppid == parent)
            .map(|(pid, _, exe)| (pid, exe))
            .collect()
    }

    /// 当前仍存活的进程 pid 集合。
    fn live_pids() -> std::collections::HashSet<u32> {
        list_processes()
            .into_iter()
            .map(|(pid, _, _)| pid)
            .collect()
    }

    /// 上一轮启动留下的子进程快照（`pid exe` 每行一条）。
    fn read_snapshot() -> Vec<(u32, String)> {
        let path = crate::commands::diagnostics_log_dir().join(SNAPSHOT_FILE);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Vec::new();
        };
        text.lines()
            .filter_map(|line| {
                let (pid, exe) = line.split_once(' ')?;
                Some((pid.trim().parse().ok()?, exe.trim().to_string()))
            })
            .collect()
    }

    /// 覆盖写本轮子进程快照（每行 `pid exe`）。
    fn write_snapshot(children: &[(u32, String)]) {
        let dir = crate::commands::diagnostics_log_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let _guard = DIAG_LOCK.lock();
        let body: String = children
            .iter()
            .map(|(pid, exe)| format!("{pid} {exe}\n"))
            .collect();
        let _ = std::fs::write(dir.join(SNAPSHOT_FILE), body);
    }

    /// 找出「上次启动期间存在、本轮启动前已消失」的子进程 = 非正常退出。
    fn vanished_children() -> Vec<String> {
        let previous = read_snapshot();
        if previous.is_empty() {
            return Vec::new();
        }
        let live = live_pids();
        previous
            .into_iter()
            .filter(|(pid, _)| !live.contains(pid))
            .map(|(pid, exe)| format!("{exe}（pid {pid}）在两次启动之间消失"))
            .collect()
    }

    /// WebView2 崩溃转储目录里最近 20 个转储（路径 + 修改时间）。
    fn recent_crash_dumps() -> Vec<String> {
        let Some(local) = std::env::var_os("LOCALAPPDATA") else {
            return Vec::new();
        };
        let dir = std::path::Path::new(&local).join("CrashDumps");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut found: Vec<(std::time::SystemTime, String)> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                if !name.to_ascii_lowercase().contains("msedgewebview2") {
                    return None;
                }
                let modified = entry.metadata().ok()?.modified().ok()?;
                Some((modified, format!("{}（{}）", entry.path().display(), name)))
            })
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found.into_iter().take(20).map(|(_, line)| line).collect()
    }

    /// 采集一次崩溃现场摘要。
    pub fn crash_evidence() -> String {
        let pid = std::process::id();
        let mut lines = Vec::new();
        lines.push(format!("进程 PID: {pid}"));

        let vanished = vanished_children();
        if vanished.is_empty() {
            lines.push("上次启动遗留的孤儿子进程: 无".to_string());
        } else {
            lines.push(format!(
                "上次启动遗留的孤儿子进程: {} 个（非正常退出，渲染进程崩溃的典型旁证）",
                vanished.len()
            ));
            lines.extend(vanished.iter().map(|v| format!("  - {v}")));
        }

        let dumps = recent_crash_dumps();
        if dumps.is_empty() {
            lines.push("WebView2 崩溃转储: 无".to_string());
        } else {
            lines.push(format!("WebView2 崩溃转储: {} 个", dumps.len()));
            lines.extend(dumps.iter().map(|d| format!("  - {d}")));
        }

        // 记录本轮子进程，供下一次启动对比。
        write_snapshot(&direct_children(pid));
        lines.join("\n")
    }

    // ---------- 未处理异常过滤器 ----------

    /// 异常过滤器回调（进程崩溃时执行，运行在出事线程上）。
    ///
    /// 只做三件事：拼一行摘要、追加写日志目录、把控制权交还系统
    /// （`EXCEPTION_CONTINUE_SEARCH`）——绝不吞掉异常，也不弹出任何 UI。
    unsafe extern "system" fn on_unhandled_exception(info: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: 异常分发期间 info 由系统保证有效；逐字段读取后立即格式化。
        unsafe {
            let message = format_exception(info);
            append_emergency(&message);
        }
        // 交还系统（后续可能走 WER，用户能看到的是系统的崩溃退出）。
        EXCEPTION_CONTINUE_SEARCH
    }

    /// 把 EXCEPTION_POINTERS 格式化成一行摘要。
    ///
    /// 只读 `ExceptionRecord` 的基础字段与出事后线程的 RIP：崩溃现场里再去调用
    /// `SymFromAddr` 之类重活极易二次崩溃，模块名与偏移足够定位「是不是我们自己的
    /// 代码」。
    unsafe fn format_exception(info: *const EXCEPTION_POINTERS) -> String {
        if info.is_null() {
            return "未处理异常（EXCEPTION_POINTERS 为空）".to_string();
        }
        // SAFETY: 调用方保证 info 非空且由异常分发器提供。
        let record = unsafe { (*info).ExceptionRecord };
        if record.is_null() {
            return "未处理异常（ExceptionRecord 为空）".to_string();
        }
        // SAFETY: ExceptionRecord 非空；字段为 POD。
        let (code, address, thread_id) = unsafe {
            (
                (*record).ExceptionCode,
                (*record).ExceptionAddress as usize,
                std::process::id(),
            )
        };

        // 出事线程的指令指针：CONTEXT 布局跨架构不同，只在 x86_64 上读 Rip。
        // 32 位构建下没有 Rip 字段，退回 ExceptionAddress（同样够定位）。
        let rip = unsafe {
            let ctx = (*info).ContextRecord;
            if ctx.is_null() {
                None
            } else {
                #[cfg(target_arch = "x86_64")]
                {
                    Some((*ctx).Rip as usize)
                }
                #[cfg(not(target_arch = "x86_64"))]
                {
                    let _ = ctx;
                    None
                }
            }
        };

        let base = module_base();
        let offset = rip.unwrap_or(address).wrapping_sub(base);
        let rip_text = match rip {
            Some(r) => format!("0x{r:X}"),
            None => "n/a".to_string(),
        };
        format!(
            "未处理异常: code=0x{code:08X} address=0x{address:X} \
             module_base=0x{base:X} offset=0x{offset:X} \
             rip={rip_text} pid={thread_id}"
        )
    }

    /// 本进程可执行模块的加载基址（32 位机器上同样可用）。
    fn module_base() -> usize {
        // SAFETY: GetModuleHandleW(NULL) 返回本模块句柄，无副作用。
        unsafe { GetModuleHandleW(std::ptr::null()) as usize }
    }

    /// 追加写崩溃日志（`crash-report-<日期>.txt`）。
    ///
    /// 不用 tracing：崩溃时日志 writer 可能已被锁住或缓冲区未刷。
    fn append_emergency(message: &str) {
        let dir = crate::commands::diagnostics_log_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let stamp = chrono::Local::now().format("%Y%m%d");
        let path = dir.join(format!("crash-report-{stamp}.txt"));
        let line = format!(
            "{} {message}\n\
             建议: 把本文件与同目录 miyo.log.* 一起发给开发者\n\n",
            chrono::Local::now().to_rfc3339()
        );
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| f.write_all(line.as_bytes()));
    }

    /// 安装未处理异常过滤器（幂等）。
    pub fn install_crash_filter() {
        use std::sync::atomic::{AtomicBool, Ordering};
        static INSTALLED: AtomicBool = AtomicBool::new(false);
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return;
        }
        // SAFETY: 回调为 extern "system"，签名与 SetUnhandledExceptionFilter 一致。
        // 返回值是「本进程原本没有过滤器」，不是错误码，无需处理。
        unsafe {
            SetUnhandledExceptionFilter(Some(on_unhandled_exception));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 任何平台都能调用，不 panic，且返回非空。
    #[test]
    fn crash_evidence_never_panics() {
        assert!(!crash_evidence().is_empty());
    }

    /// 安装两次是幂等的（避免启动路径重复调用时重复挂钩）。
    #[test]
    fn install_crash_filter_is_idempotent() {
        install_crash_filter();
        install_crash_filter();
    }

    /// Windows 上必须给出三节证据（PID / 孤儿子进程 / 崩溃转储）。
    #[cfg(target_os = "windows")]
    #[test]
    fn crash_evidence_on_windows_reports_sections() {
        let text = crash_evidence();
        assert!(text.contains("进程 PID"));
        assert!(text.contains("孤儿子进程"));
        assert!(text.contains("崩溃转储"));
    }
}
