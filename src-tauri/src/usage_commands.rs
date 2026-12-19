//! 使用统计相关的 Tauri 命令（薄封装，逻辑都在 `usage.rs` / `usage_config.rs`）。

use chrono::{Local, NaiveDate};
use serde::Serialize;
use tauri::State;

use crate::usage::{self, RangeKind, TimelineSegment, UsageShot, UsageSummary};
use crate::usage_config::UsageConfig;
use crate::AppState;

fn parse_anchor(anchor: &str) -> Result<NaiveDate, String> {
    if !crate::is_valid_date_dir(anchor) {
        return Err(format!("无效的日期: {}", anchor));
    }
    NaiveDate::parse_from_str(anchor, "%Y-%m-%d").map_err(|_| format!("无效的日期: {}", anchor))
}

#[tauri::command]
pub async fn get_usage_summary(
    range: String,
    anchor: String,
    state: State<'_, AppState>,
) -> Result<UsageSummary, String> {
    let kind = RangeKind::parse(&range)?;
    let date = parse_anchor(&anchor)?;
    let store = state.usage_store.clone();
    let screenshots_root = state.screenshots_root.clone();
    let config = state.usage_config.load().0;
    let interval = state.window_logger.interval();
    let now = Local::now();

    tokio::task::spawn_blocking(move || {
        usage::summarize(&store, &config, kind, date, interval, now, &screenshots_root)
    })
    .await
    .map_err(|e| format!("统计任务异常: {}", e))
}

#[tauri::command]
pub async fn get_usage_timeline(
    date: String,
    state: State<'_, AppState>,
) -> Result<Vec<TimelineSegment>, String> {
    let d = parse_anchor(&date)?;
    let date_str = d.format("%Y-%m-%d").to_string();
    let store = state.usage_store.clone();
    let config = state.usage_config.load().0;
    let interval = state.window_logger.interval();
    let now = Local::now();

    tokio::task::spawn_blocking(move || {
        usage::build_timeline(&store, &config, &date_str, interval, now)
    })
    .await
    .map_err(|e| format!("时间线任务异常: {}", e))
}

#[tauri::command]
pub async fn get_usage_heatmap(
    range: String,
    anchor: String,
    state: State<'_, AppState>,
) -> Result<Vec<Vec<f64>>, String> {
    let kind = RangeKind::parse(&range)?;
    let date = parse_anchor(&anchor)?;
    let store = state.usage_store.clone();
    let config = state.usage_config.load().0;
    let interval = state.window_logger.interval();
    let now = Local::now();

    tokio::task::spawn_blocking(move || {
        usage::build_heatmap(&store, &config, kind, date, interval, now)
    })
    .await
    .map_err(|e| format!("热力图任务异常: {}", e))
}

/// 范围内（或指定应用的）截图，附带按时间匹配到的窗口进程/标题。
#[tauri::command]
pub async fn get_usage_shots(
    range: String,
    anchor: String,
    app: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<UsageShot>, String> {
    let kind = RangeKind::parse(&range)?;
    let date = parse_anchor(&anchor)?;
    let store = state.usage_store.clone();
    let config = state.usage_config.load().0;
    let screenshots_root = state.screenshots_root.clone();
    let interval = state.window_logger.interval();

    tokio::task::spawn_blocking(move || {
        usage::collect_shots(
            &store,
            &config,
            &screenshots_root,
            kind,
            date,
            interval,
            app.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("截图匹配任务异常: {}", e))
}

#[tauri::command]
pub fn get_usage_config(state: State<'_, AppState>) -> UsageConfig {
    state.usage_config.load().0
}

/// 内置默认规则模板，供规则抽屉的「恢复默认规则」使用（不会自动写入文件）。
#[tauri::command]
pub fn get_builtin_usage_config() -> UsageConfig {
    UsageConfig::builtin()
}

#[tauri::command]
pub fn save_usage_config(
    config: UsageConfig,
    state: State<'_, AppState>,
) -> Result<UsageConfig, String> {
    state.usage_config.save(&config)
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageStatus {
    pub recording: bool,
    pub interval_secs: u64,
    pub log_dir: String,
    pub last_error: Option<String>,
}

#[tauri::command]
pub fn get_usage_status(state: State<'_, AppState>) -> UsageStatus {
    let (_, config_err) = state.usage_config.load();
    let last_error = state.window_logger.last_error().or(config_err);
    UsageStatus {
        recording: state.window_logger.is_running(),
        interval_secs: state.window_logger.interval(),
        log_dir: state.window_logger.log_dir().to_string_lossy().to_string(),
        last_error,
    }
}
