//! 使用统计的核心逻辑（不依赖 Tauri，便于单测）：
//! CSV 解析与缓存 → 单行时长归属 → 日/周/月汇总、时间线、热力图、截图与窗口日志匹配。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Timelike};
use serde::Serialize;

use crate::usage_config::{self, UsageConfig, UNKNOWN_CATEGORY};
use crate::window_log::clamp_interval;

pub const MS_PER_DAY: u64 = 86_400_000;

// ── 基础解析 ──────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    /// 当天 0 点起的毫秒数（来自 `time` 列）
    pub time_ms: u32,
    pub process: String,
    pub title: String,
}

/// 解析 `HH:MM:SS` 或 `HH:MM:SS.mmm` → 当天 0 点起的毫秒数。
pub fn parse_time_ms(s: &str) -> Option<u32> {
    let s = s.trim();
    let mut parts = s.split(':');
    let h: u32 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let rest = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let (sec_part, frac) = match rest.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };
    let sec: u32 = sec_part.parse().ok()?;
    let ms: u32 = match frac {
        None => 0,
        Some(f) => {
            if f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let mut digits: String = f.chars().take(3).collect();
            while digits.len() < 3 {
                digits.push('0');
            }
            digits.parse().ok()?
        }
    };
    if h > 23 || m > 59 || sec > 59 {
        return None;
    }
    Some(((h * 60 + m) * 60 + sec) * 1000 + ms)
}

/// 把毫秒数格式化成 `HH:MM:SS`。
pub fn format_time_label(time_ms: u32) -> String {
    let total_secs = time_ms / 1000;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
}

/// 解析一行 CSV（RFC 4180 子集：支持双引号包裹与 `""` 转义）。
pub fn parse_csv_line(line: &str) -> Option<Vec<String>> {
    let mut fields: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut started = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        started = true;
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else {
            match c {
                '"' if cur.is_empty() => in_quotes = true,
                ',' => fields.push(std::mem::take(&mut cur)),
                _ => cur.push(c),
            }
        }
    }
    if !started {
        return None;
    }
    fields.push(cur);
    Some(fields)
}

/// 该行除时间外没有任何信息（进程与窗口标题均为空）：不参与任何统计，
/// 但仍保留在样本序列中作为相邻行的时间边界（与排除列表行一致）。
fn is_blank_sample(sample: &Sample) -> bool {
    sample.process.trim().is_empty() && sample.title.trim().is_empty()
}

/// 解析一整天的 CSV 文本：跳过表头、空行、列数不足或时间非法的行。
pub fn parse_day_csv(content: &str) -> Vec<Sample> {
    let mut samples = Vec::new();
    for raw in content.lines() {
        let line = raw.trim_start_matches('\u{feff}').trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        let Some(fields) = parse_csv_line(line) else {
            continue;
        };
        if fields.len() < 5 {
            continue;
        }
        let Some(time_ms) = parse_time_ms(&fields[0]) else {
            continue;
        };
        samples.push(Sample {
            time_ms,
            process: fields[2].clone(),
            title: fields[4].clone(),
        });
    }
    samples
}

/// 从截图文件名解析时间：`14-30-25-412.jpg` → 当天 0 点起的毫秒数。
pub fn parse_screenshot_time_ms(filename: &str) -> Option<u32> {
    let stem = filename.rsplit_once('.').map(|(s, _)| s).unwrap_or(filename);
    let parts: Vec<&str> = stem.split('-').collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let h: u32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let s: u32 = parts[2].parse().ok()?;
    let ms: u32 = if parts.len() == 4 {
        let frac = parts[3];
        if frac.is_empty() || !frac.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let mut digits: String = frac.chars().take(3).collect();
        while digits.len() < 3 {
            digits.push('0');
        }
        digits.parse().ok()?
    } else {
        0
    };
    if h > 23 || m > 59 || s > 59 {
        return None;
    }
    Some(((h * 60 + m) * 60 + s) * 1000 + ms)
}

// ── 范围与日期 ────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeKind {
    Day,
    Week,
    Month,
}

impl RangeKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "day" => Ok(Self::Day),
            "week" => Ok(Self::Week),
            "month" => Ok(Self::Month),
            other => Err(format!("无效的统计范围: {}", other)),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

/// 范围内涉及的日期（`YYYY-MM-DD`）：日 1 天、周一到周日 7 天、自然月。
pub fn dates_in_range(kind: RangeKind, anchor: NaiveDate) -> Vec<String> {
    let fmt = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
    match kind {
        RangeKind::Day => vec![fmt(anchor)],
        RangeKind::Week => {
            let offset = anchor.weekday().num_days_from_monday() as i64;
            let start = anchor - Duration::days(offset);
            (0..7).map(|i| fmt(start + Duration::days(i))).collect()
        }
        RangeKind::Month => {
            let first = NaiveDate::from_ymd_opt(anchor.year(), anchor.month(), 1).unwrap_or(anchor);
            let (ny, nm) = if anchor.month() == 12 {
                (anchor.year() + 1, 1)
            } else {
                (anchor.year(), anchor.month() + 1)
            };
            let next_first = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap_or(first + Duration::days(31));
            let mut out = Vec::new();
            let mut d = first;
            while d < next_first {
                out.push(fmt(d));
                d += Duration::days(1);
            }
            out
        }
    }
}

/// 当前时刻在当天 0 点起的毫秒数（用于给“今天”的最后一行封顶）。
pub fn now_of_day_ms(now: DateTime<Local>) -> u32 {
    (now.num_seconds_from_midnight() * 1000 + now.timestamp_subsec_millis()) as u32
}

// ── 单行时长归属 ──────────────────────────────────────────────

/// 按文件顺序计算每一行的计入时长（毫秒）。
///
/// - 非最后一行：`min(max(next − cur, 0), cap)`，`cap = 间隔 × 2`
/// - 最后一行：`min(间隔, 到 24:00 的剩余时间, 到现在的时间)`（`now_ms` 仅查询今天时传入）
pub fn compute_durations(samples: &[Sample], interval_secs: u64, now_ms: Option<u32>) -> Vec<u64> {
    let interval_ms = clamp_interval(interval_secs) * 1000;
    let cap = interval_ms * 2;
    let mut out = Vec::with_capacity(samples.len());

    for i in 0..samples.len() {
        let cur = samples[i].time_ms;
        let d = if i + 1 < samples.len() {
            let delta = samples[i + 1].time_ms as i64 - cur as i64;
            if delta <= 0 {
                0
            } else {
                (delta as u64).min(cap)
            }
        } else {
            let to_midnight = MS_PER_DAY.saturating_sub(cur as u64);
            let mut d = interval_ms.min(to_midnight);
            if let Some(now) = now_ms {
                let remain = now as i64 - cur as i64;
                d = d.min(if remain <= 0 { 0 } else { remain as u64 });
            }
            d
        };
        out.push(d);
    }
    out
}

// ── CSV 读取与缓存 ────────────────────────────────────────────

struct CachedDay {
    mtime: Option<SystemTime>,
    len: u64,
    samples: Arc<Vec<Sample>>,
}

/// 按天读取 CSV 并缓存解析结果；文件 mtime/大小变化才重新解析。
pub struct UsageStore {
    log_dir: PathBuf,
    cache: Mutex<HashMap<String, CachedDay>>,
}

impl UsageStore {
    pub fn new(log_dir: PathBuf) -> Self {
        Self {
            log_dir,
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn load_day(&self, date: &str) -> Arc<Vec<Sample>> {
        let path = self.log_dir.join(format!("{}.csv", date));
        let meta = fs::metadata(&path).ok();
        let mtime = meta.as_ref().and_then(|m| m.modified().ok());
        let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);

        if let Ok(cache) = self.cache.lock() {
            if let Some(c) = cache.get(date) {
                if c.mtime == mtime && c.len == len {
                    return c.samples.clone();
                }
            }
        }

        let samples = match fs::read_to_string(&path) {
            Ok(content) => Arc::new(parse_day_csv(&content)),
            Err(_) => Arc::new(Vec::new()),
        };

        if let Ok(mut cache) = self.cache.lock() {
            if cache.len() > 120 {
                cache.clear();
            }
            cache.insert(
                date.to_string(),
                CachedDay {
                    mtime,
                    len,
                    samples: samples.clone(),
                },
            );
        }
        samples
    }
}

// ── 聚合结果结构 ──────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct AppUsage {
    pub app: String,
    pub process: String,
    pub category: String,
    pub seconds: f64,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CategoryUsage {
    pub category: String,
    pub seconds: f64,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayUsage {
    pub date: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageSummary {
    pub range: String,
    pub anchor: String,
    pub total_secs: f64,
    /// 范围内有记录的天数（有 CSV 且至少一条有效行）
    pub days: u32,
    pub by_app: Vec<AppUsage>,
    pub by_category: Vec<CategoryUsage>,
    pub by_day: Vec<DayUsage>,
    pub unknown_secs: f64,
    pub row_count: u64,
    /// 仅 range=day 时统计：`screenshots/<date>/` 下的图片数
    pub screenshot_count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TimelineSegment {
    pub start_ms: u32,
    pub end_ms: u32,
    pub app: String,
    pub process: String,
    pub title: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageShot {
    pub filepath: String,
    pub date: String,
    pub time_ms: u32,
    pub time_label: String,
    pub process: String,
    pub title: String,
    pub app: String,
    pub category: String,
}

// ── 统计截图数量 ──────────────────────────────────────────────

pub fn count_screenshots(screenshots_root: &Path, date: &str) -> u64 {
    let Ok(entries) = fs::read_dir(screenshots_root.join(date)) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            let path = e.path();
            if !path.is_file() {
                return false;
            }
            matches!(
                path.extension()
                    .and_then(|x| x.to_str())
                    .map(|x| x.to_lowercase())
                    .as_deref(),
                Some("png") | Some("jpg") | Some("jpeg")
            )
        })
        .count() as u64
}

// ── 汇总 ──────────────────────────────────────────────────────

struct AppAcc {
    process: String,
    category: String,
    ms: u64,
}

pub fn summarize(
    store: &UsageStore,
    config: &UsageConfig,
    kind: RangeKind,
    anchor: NaiveDate,
    interval_secs: u64,
    now: DateTime<Local>,
    screenshots_root: &Path,
) -> UsageSummary {
    let today = now.format("%Y-%m-%d").to_string();
    let now_ms = now_of_day_ms(now);
    let dates = dates_in_range(kind, anchor);

    let mut apps: HashMap<String, AppAcc> = HashMap::new();
    let mut categories: HashMap<String, u64> = HashMap::new();
    let mut by_day: Vec<DayUsage> = Vec::new();
    let mut total_ms: u64 = 0;
    let mut unknown_ms: u64 = 0;
    let mut row_count: u64 = 0;
    let mut days: u32 = 0;

    for date in &dates {
        let samples = store.load_day(date);
        if samples.is_empty() {
            continue;
        }
        let durations = compute_durations(
            &samples,
            interval_secs,
            if *date == today { Some(now_ms) } else { None },
        );

        let mut day_ms: u64 = 0;
        let mut day_rows: u64 = 0;
        for (sample, ms) in samples.iter().zip(durations.iter().copied()) {
            if ms == 0 {
                continue;
            }
            // 除时间外没有任何信息的空行：不计入时长，也不进入任何统计
            if is_blank_sample(sample) {
                continue;
            }
            // 排除列表命中的行：不计入时长，也不进入任何统计
            if usage_config::is_excluded(config, &sample.process, &sample.title) {
                continue;
            }
            day_ms += ms;
            total_ms += ms;
            day_rows += 1;

            let resolved = usage_config::resolve(config, &sample.process, &sample.title);
            if resolved.category == UNKNOWN_CATEGORY {
                unknown_ms += ms;
            }
            *categories.entry(resolved.category.clone()).or_insert(0) += ms;

            let entry = apps.entry(resolved.app.clone()).or_insert_with(|| AppAcc {
                process: String::new(),
                category: resolved.category.clone(),
                ms: 0,
            });
            if entry.process.is_empty() && !sample.process.trim().is_empty() {
                entry.process = sample.process.trim().to_string();
            }
            entry.category = resolved.category;
            entry.ms += ms;
        }
        // 全天都是被排除的行（或没有有效时长）时，不算作有记录的一天
        if day_ms == 0 {
            continue;
        }
        days += 1;
        row_count += day_rows;
        by_day.push(DayUsage {
            date: date.clone(),
            seconds: day_ms as f64 / 1000.0,
        });
    }

    let pct = |ms: u64| -> f64 {
        if total_ms == 0 {
            0.0
        } else {
            ms as f64 / total_ms as f64 * 100.0
        }
    };

    let mut by_app: Vec<AppUsage> = apps
        .into_iter()
        .map(|(app, acc)| AppUsage {
            app,
            process: acc.process,
            category: acc.category,
            seconds: acc.ms as f64 / 1000.0,
            percent: pct(acc.ms),
        })
        .collect();
    by_app.sort_by(|a, b| b.seconds.partial_cmp(&a.seconds).unwrap_or(std::cmp::Ordering::Equal));

    let mut by_category: Vec<CategoryUsage> = categories
        .into_iter()
        .map(|(category, ms)| CategoryUsage {
            category,
            seconds: ms as f64 / 1000.0,
            percent: pct(ms),
        })
        .collect();
    by_category.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let screenshot_count = if kind == RangeKind::Day {
        count_screenshots(screenshots_root, &dates[0])
    } else {
        0
    };

    UsageSummary {
        range: kind.as_str().to_string(),
        anchor: anchor.format("%Y-%m-%d").to_string(),
        total_secs: total_ms as f64 / 1000.0,
        days,
        by_app,
        by_category,
        by_day,
        unknown_secs: unknown_ms as f64 / 1000.0,
        row_count,
        screenshot_count,
    }
}

// ── 当日时间线 ────────────────────────────────────────────────

/// 相邻且映射到同一应用（同应用名、同类别）的行合并成一段。
/// 不要求进程相同：例如游戏客户端与对局进程都归到「英雄联盟」时，时间线保持连续。
pub fn build_timeline(
    store: &UsageStore,
    config: &UsageConfig,
    date: &str,
    interval_secs: u64,
    now: DateTime<Local>,
) -> Vec<TimelineSegment> {
    let today = now.format("%Y-%m-%d").to_string();
    let samples = store.load_day(date);
    if samples.is_empty() {
        return Vec::new();
    }
    let durations = compute_durations(
        &samples,
        interval_secs,
        if date == today {
            Some(now_of_day_ms(now))
        } else {
            None
        },
    );

    let mut segments: Vec<TimelineSegment> = Vec::new();
    for (sample, ms) in samples.iter().zip(durations.iter().copied()) {
        if ms == 0 {
            continue;
        }
        if is_blank_sample(sample) || usage_config::is_excluded(config, &sample.process, &sample.title) {
            continue;
        }
        let end_ms = ((sample.time_ms as u64 + ms).min(MS_PER_DAY)) as u32;
        let resolved = usage_config::resolve(config, &sample.process, &sample.title);

        if let Some(last) = segments.last_mut() {
            if last.app == resolved.app
                && last.category == resolved.category
                && last.end_ms == sample.time_ms
            {
                last.end_ms = end_ms;
                if !sample.title.is_empty() {
                    last.title = sample.title.clone();
                }
                continue;
            }
        }

        segments.push(TimelineSegment {
            start_ms: sample.time_ms,
            end_ms,
            app: resolved.app,
            process: sample.process.clone(),
            title: sample.title.clone(),
            category: resolved.category,
        });
    }
    segments
}

// ── 热力图（星期 × 小时） ─────────────────────────────────────

/// 返回 7 行（周一=0）× 24 列，单位为秒。
pub fn build_heatmap(
    store: &UsageStore,
    config: &UsageConfig,
    kind: RangeKind,
    anchor: NaiveDate,
    interval_secs: u64,
    now: DateTime<Local>,
) -> Vec<Vec<f64>> {
    let mut grid = vec![vec![0f64; 24]; 7];
    let today = now.format("%Y-%m-%d").to_string();
    let now_ms = now_of_day_ms(now);

    for date in dates_in_range(kind, anchor) {
        let Ok(d) = NaiveDate::parse_from_str(&date, "%Y-%m-%d") else {
            continue;
        };
        let wd = d.weekday().num_days_from_monday() as usize;
        let samples = store.load_day(&date);
        if samples.is_empty() {
            continue;
        }
        let durations = compute_durations(
            &samples,
            interval_secs,
            if date == today { Some(now_ms) } else { None },
        );
        for (sample, ms) in samples.iter().zip(durations.iter().copied()) {
            if ms == 0 {
                continue;
            }
            if is_blank_sample(sample) || usage_config::is_excluded(config, &sample.process, &sample.title) {
                continue;
            }
            let hour = ((sample.time_ms / 3_600_000) as usize).min(23);
            grid[wd][hour] += ms as f64 / 1000.0;
        }
    }
    grid
}

// ── 截图与窗口日志匹配 ────────────────────────────────────────

/// 返回范围内（或指定应用的）截图，并附带按时间匹配到的窗口进程/标题。
pub fn collect_shots(
    store: &UsageStore,
    config: &UsageConfig,
    screenshots_root: &Path,
    kind: RangeKind,
    anchor: NaiveDate,
    interval_secs: u64,
    app_filter: Option<&str>,
) -> Vec<UsageShot> {
    let tolerance_ms = clamp_interval(interval_secs) * 1000 + 1000;
    let mut out: Vec<UsageShot> = Vec::new();

    for date in dates_in_range(kind, anchor) {
        let dir = screenshots_root.join(&date);
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<(u32, PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .unwrap_or_default();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some(ms) = parse_screenshot_time_ms(name) else {
                continue;
            };
            files.push((ms, path));
        }
        if files.is_empty() {
            continue;
        }
        files.sort_by_key(|(ms, _)| *ms);

        let samples = store.load_day(&date);
        for (shot_ms, path) in files {
            // 取截图时刻之前最近的一条日志，容差 = 记录间隔 + 1 秒
            let idx = samples.partition_point(|s| s.time_ms <= shot_ms);
            let matched = if idx > 0 {
                let s = &samples[idx - 1];
                if u64::from(shot_ms.saturating_sub(s.time_ms)) <= tolerance_ms {
                    Some(s)
                } else {
                    None
                }
            } else {
                None
            };
            let (process, title) = matched
                .map(|s| (s.process.clone(), s.title.clone()))
                .unwrap_or_default();
            // 匹配到空行（除时间外无信息）或被排除的窗口时，这张截图也不进入统计
            if let Some(s) = matched {
                if is_blank_sample(s) || usage_config::is_excluded(config, &process, &title) {
                    continue;
                }
            }
            let resolved = usage_config::resolve(config, &process, &title);
            if let Some(filter) = app_filter {
                if !filter.is_empty() && resolved.app != filter {
                    continue;
                }
            }
            out.push(UsageShot {
                filepath: path.to_string_lossy().to_string(),
                date: date.clone(),
                time_ms: shot_ms,
                time_label: format_time_label(shot_ms),
                process,
                title,
                app: resolved.app,
                category: resolved.category,
            });
        }
    }

    out.sort_by(|a, b| a.date.cmp(&b.date).then(a.time_ms.cmp(&b.time_ms)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage_config::{ExcludeRule, UsageRule};

    fn s(time: &str, process: &str, title: &str) -> Sample {
        Sample {
            time_ms: parse_time_ms(time).unwrap(),
            process: process.into(),
            title: title.into(),
        }
    }

    #[test]
    fn parse_time_variants() {
        assert_eq!(parse_time_ms("09:00:00.000"), Some(9 * 3_600_000));
        assert_eq!(parse_time_ms("09:00:05.5"), Some(9 * 3_600_000 + 5500));
        assert_eq!(parse_time_ms("23:59:59.999"), Some(86_399_999));
        assert_eq!(parse_time_ms("24:00:00"), None);
        assert_eq!(parse_time_ms("12:60:00"), None);
        assert_eq!(parse_time_ms("abc"), None);
        assert_eq!(parse_time_ms("12:00:00.x1"), None);
    }

    #[test]
    fn screenshot_filename_time() {
        assert_eq!(parse_screenshot_time_ms("14-30-25-412.jpg"), Some(14 * 3_600_000 + 30 * 60_000 + 25_412));
        assert_eq!(parse_screenshot_time_ms("00-00-00-000.png"), Some(0));
        assert_eq!(parse_screenshot_time_ms("bad.jpg"), None);
        assert_eq!(parse_screenshot_time_ms("25-00-00-000.jpg"), None);
    }

    #[test]
    fn csv_parse_handles_bom_header_and_quotes() {
        let content = "\u{feff}time,pid,process,exe_path,window_title\n\
09:00:00.000,100,Code.exe,C:\\Code.exe,\"main.rs - a, b - \"\"VS Code\"\"\"\n\
09:00:05.000,,,,\n\
broken line\n\
09:00:10.000,200,WeChat.exe,C:\\WeChat.exe,微信\n";
        let samples = parse_day_csv(content);
        assert_eq!(samples.len(), 3);
        assert_eq!(samples[0].process, "Code.exe");
        assert_eq!(samples[0].title, "main.rs - a, b - \"VS Code\"");
        assert_eq!(samples[1].process, "");
        assert_eq!(samples[1].title, "");
        assert_eq!(samples[2].title, "微信");
    }

    #[test]
    fn durations_normal_cap_negative_and_last() {
        let samples = vec![
            s("09:00:00.000", "a", ""),
            s("09:00:05.000", "a", ""),
            s("09:00:10.000", "b", ""),
            s("09:12:40.000", "b", ""),
            s("09:12:45.000", "b", ""),
        ];
        // 间隔 5s → cap 10s
        let d = compute_durations(&samples, 5, None);
        assert_eq!(d, vec![5000, 5000, 10_000, 5000, 5000]);
    }

    #[test]
    fn durations_clock_back_and_now_cap() {
        let samples = vec![
            s("12:00:00.000", "a", ""),
            s("12:00:05.000", "a", ""),
            s("11:59:50.000", "a", ""),
        ];
        let d = compute_durations(&samples, 5, None);
        assert_eq!(d[0], 5000);
        assert_eq!(d[1], 0); // 时钟回拨，负差值计 0
        assert_eq!(d[2], 5000);

        // 最后一行按 now 封顶：刚采完 2 秒
        let two = vec![s("14:30:00.000", "a", "")];
        let now = parse_time_ms("14:30:02.000").unwrap();
        assert_eq!(compute_durations(&two, 5, Some(now)), vec![2000]);
        // 最后一行不超过当天 24:00
        let late = vec![s("23:59:58.000", "a", "")];
        assert_eq!(compute_durations(&late, 5, None), vec![2000]);
    }

    #[test]
    fn week_and_month_dates() {
        let anchor = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap(); // 周六
        let week = dates_in_range(RangeKind::Week, anchor);
        assert_eq!(week.len(), 7);
        assert_eq!(week[0], "2026-12-14");
        assert_eq!(week[6], "2026-12-20");
        let month = dates_in_range(RangeKind::Month, anchor);
        assert_eq!(month.len(), 31);
        assert_eq!(month[0], "2026-12-01");
        assert_eq!(month[30], "2026-12-31");
    }

    #[test]
    fn summarize_maps_rules_and_unmatched_process() {
        let dir = std::env::temp_dir().join(format!("ss-usage-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let csv = "\u{feff}time,pid,process,exe_path,window_title\n\
09:00:00.000,1,Code.exe,C:\\Code.exe,foreground.rs - VS Code\n\
09:00:05.000,1,Code.exe,C:\\Code.exe,foreground.rs - VS Code\n\
09:00:10.000,2,chrome.exe,C:\\chrome.exe,GitHub - PR\n\
09:00:15.000,2,chrome.exe,C:\\chrome.exe,GitHub - PR\n\
09:00:20.000,3,foo.exe,C:\\foo.exe,Foo Window\n";
        fs::write(dir.join("2026-12-19.csv"), csv).unwrap();

        let config = UsageConfig {
            categories: vec!["开发".into(), "其他".into()],
            rules: vec![
                UsageRule {
                    match_process: "Code.exe".into(),
                    match_title_contains: "".into(),
                    app_name: "VS Code".into(),
                    category: "开发".into(),
                },
                UsageRule {
                    match_process: "chrome.exe".into(),
                    match_title_contains: "GitHub".into(),
                    app_name: "GitHub".into(),
                    category: "开发".into(),
                },
            ],
            exclude_rules: Vec::new(),
        };
        let store = UsageStore::new(dir.clone());
        let anchor = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let now = Local::now();
        // 用固定日期做锚点时 now 不是 12-19，最后一行按间隔计
        let sum = summarize(&store, &config, RangeKind::Day, anchor, 5, now, &dir);

        assert_eq!(sum.days, 1);
        assert_eq!(sum.row_count, 5);
        assert!((sum.total_secs - 25.0).abs() < 0.001);
        let vscode = sum.by_app.iter().find(|a| a.app == "VS Code").unwrap();
        assert_eq!(vscode.seconds, 10.0);
        let github = sum.by_app.iter().find(|a| a.app == "GitHub").unwrap();
        assert_eq!(github.seconds, 10.0);
        // 未命中规则的进程：应用名用进程名本身，类别落入「其他」
        let foo = sum.by_app.iter().find(|a| a.app == "foo.exe").unwrap();
        assert_eq!(foo.seconds, 5.0);
        assert_eq!(foo.category, "其他");
        assert_eq!(sum.unknown_secs, 0.0);
        assert_eq!(sum.by_category.iter().find(|c| c.category == "开发").unwrap().seconds, 20.0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn blank_rows_not_counted_but_keep_time_boundary() {
        let dir = std::env::temp_dir().join(format!("ss-usage-blank-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("2026-12-19")).unwrap();
        let csv = "\u{feff}time,pid,process,exe_path,window_title\n\
09:00:00.000,,Code.exe,,main.rs - VS Code\n\
09:00:05.000,,Code.exe,,main.rs - VS Code\n\
09:00:10.000,,,,\n\
09:00:15.000,,,,\n\
09:00:20.000,,chrome.exe,,GitHub - PR\n\
09:00:25.000,,chrome.exe,,GitHub - PR\n";
        fs::write(dir.join("2026-12-19.csv"), csv).unwrap();
        // 截图：09:00:03 命中 Code.exe；09:00:12 命中空行（应被跳过）；09:00:27 命中 chrome.exe
        for f in ["09-00-03-000.jpg", "09-00-12-000.jpg", "09-00-27-000.jpg"] {
            fs::write(dir.join("2026-12-19").join(f), b"x").unwrap();
        }

        let rule = |proc: &str, app: &str, cat: &str| UsageRule {
            match_process: proc.into(),
            match_title_contains: "".into(),
            app_name: app.into(),
            category: cat.into(),
        };
        let config = UsageConfig {
            categories: vec!["开发".into(), "浏览器".into(), "其他".into()],
            rules: vec![
                rule("Code.exe", "VS Code", "开发"),
                rule("chrome.exe", "Google Chrome", "浏览器"),
            ],
            exclude_rules: Vec::new(),
        };
        let store = UsageStore::new(dir.clone());
        let anchor = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let now = Local::now();

        // 汇总：空行不计时长、不计行数，也不产生「未知」；前后两行仍只算到空行时刻（各 5s）
        let sum = summarize(&store, &config, RangeKind::Day, anchor, 5, now, &dir);
        assert_eq!(sum.days, 1);
        assert_eq!(sum.row_count, 4);
        assert!((sum.total_secs - 20.0).abs() < 0.001);
        assert_eq!(sum.unknown_secs, 0.0);
        assert!(sum.by_category.iter().all(|c| c.category != "未知"));
        assert_eq!(sum.by_app.iter().find(|a| a.app == "VS Code").unwrap().seconds, 10.0);
        assert_eq!(sum.by_app.iter().find(|a| a.app == "Google Chrome").unwrap().seconds, 10.0);
        assert_eq!(sum.by_app.len(), 2);

        // 时间线：空行处断开，不出现未知段
        let segs = build_timeline(&store, &config, "2026-12-19", 5, now);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].app, "VS Code");
        assert_eq!(segs[0].start_ms, parse_time_ms("09:00:00.000").unwrap());
        assert_eq!(segs[0].end_ms, parse_time_ms("09:00:10.000").unwrap());
        assert_eq!(segs[1].app, "Google Chrome");
        assert_eq!(segs[1].start_ms, parse_time_ms("09:00:20.000").unwrap());
        assert_eq!(segs[1].end_ms, parse_time_ms("09:00:30.000").unwrap());

        // 热力图：只累计 20 秒
        let grid = build_heatmap(&store, &config, RangeKind::Day, anchor, 5, now);
        let wd = anchor.weekday().num_days_from_monday() as usize;
        assert!((grid[wd][9] - 20.0).abs() < 0.001);

        // 截图匹配：匹配到空行的截图一并跳过
        let shots = collect_shots(&store, &config, &dir, RangeKind::Day, anchor, 5, None);
        let apps: Vec<&str> = shots.iter().map(|s| s.app.as_str()).collect();
        assert_eq!(apps, vec!["VS Code", "Google Chrome"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn timeline_merges_same_app_across_processes() {
        let dir = std::env::temp_dir().join(format!("ss-usage-timeline-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let csv = "\u{feff}time,pid,process,exe_path,window_title\n\
09:00:00.000,,LeagueClient.exe,,League of Legends\n\
09:00:05.000,,LeagueClient.exe,,League of Legends\n\
09:00:10.000,,League of Legends.exe,,League of Legends (TM) Client\n\
09:00:15.000,,League of Legends.exe,,League of Legends (TM) Client\n\
09:00:20.000,,chrome.exe,,Bing\n\
09:00:25.000,,chrome.exe,,Bing\n";
        fs::write(dir.join("2026-12-19.csv"), csv).unwrap();

        let rule = |proc: &str, app: &str, cat: &str| UsageRule {
            match_process: proc.into(),
            match_title_contains: "".into(),
            app_name: app.into(),
            category: cat.into(),
        };
        let config = UsageConfig {
            categories: vec!["游戏".into(), "浏览器".into(), "其他".into()],
            rules: vec![
                rule("LeagueClient.exe", "英雄联盟", "游戏"),
                rule("League of Legends.exe", "英雄联盟", "游戏"),
                rule("chrome.exe", "Google Chrome", "浏览器"),
            ],
            exclude_rules: Vec::new(),
        };
        let store = UsageStore::new(dir.clone());
        let segs = build_timeline(&store, &config, "2026-12-19", 5, Local::now());

        // 客户端与对局进程不同，但同属「英雄联盟」，应合并成一段
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].app, "英雄联盟");
        assert_eq!(segs[0].start_ms, parse_time_ms("09:00:00.000").unwrap());
        assert_eq!(segs[0].end_ms, parse_time_ms("09:00:20.000").unwrap());
        assert_eq!(segs[0].title, "League of Legends (TM) Client");
        assert_eq!(segs[1].app, "Google Chrome");
        assert_eq!(segs[1].start_ms, parse_time_ms("09:00:20.000").unwrap());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn excluded_samples_skipped_in_summary_timeline_heatmap() {
        let dir = std::env::temp_dir().join(format!("ss-usage-exclude-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let csv = "\u{feff}time,pid,process,exe_path,window_title\n\
09:00:00.000,,explorer.exe,,Program Manager\n\
09:00:05.000,,explorer.exe,,Program Manager\n\
09:00:10.000,,Code.exe,,main.rs - VS Code\n\
09:00:15.000,,Code.exe,,main.rs - VS Code\n";
        fs::write(dir.join("2026-12-19.csv"), csv).unwrap();

        let config = UsageConfig {
            categories: vec!["开发".into(), "系统工具".into(), "其他".into()],
            rules: vec![
                UsageRule {
                    match_process: "Code.exe".into(),
                    match_title_contains: "".into(),
                    app_name: "VS Code".into(),
                    category: "开发".into(),
                },
                UsageRule {
                    match_process: "explorer.exe".into(),
                    match_title_contains: "".into(),
                    app_name: "文件资源管理器".into(),
                    category: "系统工具".into(),
                },
            ],
            exclude_rules: vec![ExcludeRule {
                match_process: "explorer.exe".into(),
                match_title_contains: "".into(),
            }],
        };
        let store = UsageStore::new(dir.clone());
        let anchor = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let now = Local::now();

        let sum = summarize(&store, &config, RangeKind::Day, anchor, 5, now, &dir);
        assert!((sum.total_secs - 10.0).abs() < 0.001, "只统计未被排除的 10 秒");
        assert_eq!(sum.row_count, 2);
        assert_eq!(sum.by_app.len(), 1);
        assert_eq!(sum.by_app[0].app, "VS Code");
        assert!(sum.by_category.iter().all(|c| c.category != "系统工具"));

        let segs = build_timeline(&store, &config, "2026-12-19", 5, now);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].app, "VS Code");
        assert_eq!(segs[0].start_ms, parse_time_ms("09:00:10.000").unwrap());
        assert_eq!(segs[0].end_ms, parse_time_ms("09:00:20.000").unwrap());

        let grid = build_heatmap(&store, &config, RangeKind::Day, anchor, 5, now);
        let wd = anchor.weekday().num_days_from_monday() as usize;
        assert!((grid[wd][9] - 10.0).abs() < 0.001);

        let _ = fs::remove_dir_all(&dir);
    }
}
