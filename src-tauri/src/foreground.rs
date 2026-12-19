//! 前台窗口采样（Win32）。
//!
//! 调用链：
//! `GetForegroundWindow` → `GetWindowThreadProcessId` 拿 PID
//!   → 第 1 级：`OpenProcess` + `QueryFullProcessImageNameW` 拿完整 exe 路径
//!   → 第 2 级：失败（管理员窗口 / 反作弊游戏拦截句柄）时用 `CreateToolhelp32Snapshot`
//!     按 PID 查进程名（不打开目标进程句柄，受保护进程也在列表里）
//!   → 第 3 级：仍失败则 process / exe_path 留空，只保留窗口标题
//!
//! 窗口标题不依赖 `OpenProcess`，任何一级失败都照常读取。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
};

/// 一次采样得到的前台窗口信息。取不到的字段为空字符串，不报错。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForegroundInfo {
    pub pid: u32,
    /// exe 文件名（如 `Code.exe`），取不到为空
    pub process: String,
    /// 完整路径，第 2/3 级降级时为空
    pub exe_path: String,
    /// 窗口标题，可能为空
    pub title: String,
}

/// 第 2 级快照结果的缓存时长：游戏/管理员窗口一直开着时不用每拍都枚举进程
const PID_CACHE_TTL: Duration = Duration::from_secs(300);
/// 缓存条数上限，防止长时间运行无限增长
const PID_CACHE_MAX: usize = 512;

static PID_CACHE: OnceLock<Mutex<HashMap<u32, (String, Instant)>>> = OnceLock::new();

fn pid_cache() -> &'static Mutex<HashMap<u32, (String, Instant)>> {
    PID_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 采样一次前台窗口。
///
/// - 前台窗口为空（锁屏、UAC 安全桌面等）返回 `None`，调用方按「空记录」写一行
/// - 任何一步失败都尽量降级返回部分信息，不 panic
pub fn sample_foreground() -> Option<ForegroundInfo> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let title = window_title(hwnd);

        if pid == 0 {
            return Some(ForegroundInfo {
                pid: 0,
                process: String::new(),
                exe_path: String::new(),
                title,
            });
        }

        let (process, exe_path) = process_info(pid);
        Some(ForegroundInfo {
            pid,
            process,
            exe_path,
            title,
        })
    }
}

/// 读取窗口标题。换行符替换为空格，保证 CSV 一行一条。
unsafe fn window_title(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let n = GetWindowTextW(hwnd, &mut buf);
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string()
}

/// 进程名降级链：OpenProcess → Toolhelp32 快照 → 空。
fn process_info(pid: u32) -> (String, String) {
    if let Some((name, path)) = process_info_by_handle(pid) {
        return (name, path);
    }
    if let Some(name) = snapshot_process_name_cached(pid) {
        return (name, String::new());
    }
    (String::new(), String::new())
}

/// 第 1 级：打开进程句柄查询完整路径。
fn process_info_by_handle(pid: u32) -> Option<(String, String)> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !ok || size == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        let name = Path::new(&path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if name.is_empty() {
            return None;
        }
        Some((name, path))
    }
}

/// 第 2 级：带短缓存的进程快照查询。
fn snapshot_process_name_cached(pid: u32) -> Option<String> {
    let cache = pid_cache();
    let mut map = cache.lock().ok()?;

    if let Some((name, at)) = map.get(&pid) {
        if at.elapsed() < PID_CACHE_TTL {
            return Some(name.clone());
        }
    }

    let name = unsafe { snapshot_process_name(pid) };
    match &name {
        Some(n) => {
            if map.len() >= PID_CACHE_MAX {
                map.clear();
            }
            map.insert(pid, (n.clone(), Instant::now()));
        }
        None => {
            map.remove(&pid);
        }
    }
    name
}

/// 枚举系统进程列表按 PID 找 exe 文件名。不需要目标进程的句柄。
unsafe fn snapshot_process_name(pid: u32) -> Option<String> {
    let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    let mut found = None;
    if Process32FirstW(snap, &mut entry).is_ok() {
        loop {
            if entry.th32ProcessID == pid {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if !name.is_empty() {
                    found = Some(name);
                }
                break;
            }
            if Process32NextW(snap, &mut entry).is_err() {
                break;
            }
        }
    }
    let _ = CloseHandle(snap);
    found
}
