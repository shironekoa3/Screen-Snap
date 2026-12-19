//! 前台窗口采样计时器 + 按天 CSV 日志。
//!
//! 生命周期跟随「定时截图」：`start_capture_loop` 成功启动时调用 `start()`，
//! `stop_capture` 时调用 `stop()`。每次采样写一行，文件为
//! `<程序目录>/window_logs/YYYY-MM-DD.csv`，UTF-8 带 BOM。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Local;

use crate::foreground::{self, ForegroundInfo};

/// 日志目录名（与 screenshots/ 平级）
pub const LOG_DIR_NAME: &str = "window_logs";
pub const DEFAULT_INTERVAL_SECS: u64 = 5;
pub const MIN_INTERVAL_SECS: u64 = 1;
pub const MAX_INTERVAL_SECS: u64 = 3600;

const CSV_HEADER: &str = "time,pid,process,exe_path,window_title";
/// 取消等待时每次检查的步长
const WAIT_STEP_MS: u64 = 200;

/// 把间隔限制在合理范围（后端兜底，防止 0 秒空转）
pub fn clamp_interval(secs: u64) -> u64 {
    secs.clamp(MIN_INTERVAL_SECS, MAX_INTERVAL_SECS)
}

pub struct WindowLogger {
    interval_secs: Arc<AtomicU64>,
    running: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    log_dir: PathBuf,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl WindowLogger {
    pub fn new(log_dir: PathBuf) -> Self {
        Self {
            interval_secs: Arc::new(AtomicU64::new(DEFAULT_INTERVAL_SECS)),
            running: Arc::new(AtomicBool::new(false)),
            last_error: Arc::new(Mutex::new(None)),
            log_dir,
            task: Mutex::new(None),
        }
    }

    pub fn log_dir(&self) -> &Path {
        &self.log_dir
    }

    pub fn interval(&self) -> u64 {
        self.interval_secs.load(Ordering::SeqCst)
    }

    /// 设置采样间隔（clamp 后存内存原子值，计时器下一拍生效）
    pub fn set_interval(&self, secs: u64) {
        self.interval_secs.store(clamp_interval(secs), Ordering::SeqCst);
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|e| e.clone())
    }

    /// 启动采样任务；已在运行则忽略。
    pub fn start(&self) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }

        let interval = self.interval_secs.clone();
        let running = self.running.clone();
        let last_error = self.last_error.clone();
        let log_dir = self.log_dir.clone();

        let handle = tauri::async_runtime::spawn(async move {
            run_loop(interval, running, last_error, log_dir).await;
        });

        if let Ok(mut slot) = self.task.lock() {
            *slot = Some(handle);
        }
    }

    /// 停止采样任务。
    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut slot) = self.task.lock() {
            if let Some(handle) = slot.take() {
                handle.abort();
            }
        }
    }
}

async fn run_loop(
    interval: Arc<AtomicU64>,
    running: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    log_dir: PathBuf,
) {
    while running.load(Ordering::SeqCst) {
        // 采样本身只有几百微秒~几毫秒，直接在任务里同步做
        let info = foreground::sample_foreground();
        let now = Local::now();
        let date = now.format("%Y-%m-%d").to_string();
        let time = now.format("%H:%M:%S%.3f").to_string();

        match append_row(&log_dir, &date, &time, info.as_ref()) {
            Ok(()) => {
                if let Ok(mut err) = last_error.lock() {
                    *err = None;
                }
            }
            Err(e) => {
                // 写盘失败（比如 CSV 正被 Excel 占用）不中断计时器，下一拍重试
                if let Ok(mut err) = last_error.lock() {
                    *err = Some(e);
                }
            }
        }

        // 可取消的等待：每 200ms 检查一次停止标志，设置改动下一拍生效
        let wait_ms = clamp_interval(interval.load(Ordering::SeqCst)) * 1000;
        let mut waited = 0u64;
        while waited < wait_ms && running.load(Ordering::SeqCst) {
            let step = WAIT_STEP_MS.min(wait_ms - waited);
            tokio::time::sleep(Duration::from_millis(step)).await;
            waited += step;
        }
    }
}

/// 追加一行到当天的 CSV。文件不存在或为空时先写 BOM + 表头。
pub fn append_row(
    log_dir: &Path,
    date: &str,
    time: &str,
    info: Option<&ForegroundInfo>,
) -> Result<(), String> {
    fs::create_dir_all(log_dir).map_err(|e| format!("创建窗口日志目录失败: {}", e))?;
    let path = log_dir.join(format!("{}.csv", date));

    let needs_header = match fs::metadata(&path) {
        Ok(meta) => meta.len() == 0,
        Err(_) => true,
    };

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("打开窗口日志失败（可能被其他程序占用）: {}", e))?;

    let mut buf = String::new();
    if needs_header {
        buf.push('\u{feff}');
        buf.push_str(CSV_HEADER);
        buf.push('\n');
    }
    buf.push_str(&format_row(time, info));

    file.write_all(buf.as_bytes())
        .map_err(|e| format!("写入窗口日志失败: {}", e))?;
    file.flush()
        .map_err(|e| format!("刷新窗口日志失败: {}", e))?;
    Ok(())
}

/// 拼一行 CSV：`time,pid,process,exe_path,window_title`。
pub fn format_row(time: &str, info: Option<&ForegroundInfo>) -> String {
    let (pid, process, exe_path, title) = match info {
        Some(i) => (
            if i.pid == 0 {
                String::new()
            } else {
                i.pid.to_string()
            },
            i.process.as_str(),
            i.exe_path.as_str(),
            i.title.as_str(),
        ),
        None => (String::new(), "", "", ""),
    };

    format!(
        "{},{},{},{},{}\n",
        csv_escape(time),
        csv_escape(&pid),
        csv_escape(process),
        csv_escape(exe_path),
        csv_escape(title)
    )
}

/// RFC 4180 转义：字段含逗号、引号、换行时用双引号包裹，内部引号翻倍。
pub fn csv_escape(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_escape_plain() {
        assert_eq!(csv_escape("Code.exe"), "Code.exe");
        assert_eq!(csv_escape("C:\\Program Files\\a.exe"), "C:\\Program Files\\a.exe");
    }

    #[test]
    fn csv_escape_special() {
        assert_eq!(csv_escape("a,b"), "\"a,b\"");
        assert_eq!(csv_escape("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_escape("line1\nline2"), "\"line1\nline2\"");
    }

    #[test]
    fn format_row_empty_and_full() {
        assert_eq!(format_row("09:00:00.000", None), "09:00:00.000,,,,\n");
        let info = ForegroundInfo {
            pid: 1234,
            process: "Code.exe".into(),
            exe_path: "C:\\VS Code\\Code.exe".into(),
            title: "a, b - Visual Studio Code".into(),
        };
        assert_eq!(
            format_row("09:00:05.000", Some(&info)),
            "09:00:05.000,1234,Code.exe,C:\\VS Code\\Code.exe,\"a, b - Visual Studio Code\"\n"
        );
    }

    #[test]
    fn clamp_bounds() {
        assert_eq!(clamp_interval(0), 1);
        assert_eq!(clamp_interval(5), 5);
        assert_eq!(clamp_interval(999_999), 3600);
    }
}
