/** 使用统计相关的共享类型（与 Rust 端 serde 输出字段一一对应） */

export type UsageRange = 'day' | 'week' | 'month';

export interface AppUsage {
  app: string;
  process: string;
  category: string;
  seconds: number;
  percent: number;
}

export interface CategoryUsage {
  category: string;
  seconds: number;
  percent: number;
}

export interface DayUsage {
  date: string;
  seconds: number;
}

export interface UsageSummary {
  range: UsageRange;
  anchor: string;
  total_secs: number;
  /** 范围内有记录的天数（有 CSV 且至少一条有效行） */
  days: number;
  by_app: AppUsage[];
  by_category: CategoryUsage[];
  by_day: DayUsage[];
  unknown_secs: number;
  row_count: number;
  /** 仅日视图：screenshots/<date>/ 下的图片数 */
  screenshot_count: number;
}

export interface TimelineSegment {
  start_ms: number;
  end_ms: number;
  app: string;
  process: string;
  title: string;
  category: string;
}

export interface UsageShot {
  filepath: string;
  date: string;
  time_ms: number;
  time_label: string;
  process: string;
  title: string;
  app: string;
  category: string;
}

export interface UsageRule {
  match_process: string;
  match_title_contains: string;
  app_name: string;
  category: string;
}

/** 排除项：命中后不计入时长、也不进入任何统计（匹配语义同 UsageRule） */
export interface ExcludeRule {
  match_process: string;
  match_title_contains: string;
}

export interface UsageConfig {
  categories: string[];
  rules: UsageRule[];
  exclude_rules: ExcludeRule[];
}

export interface UsageStatus {
  recording: boolean;
  interval_secs: number;
  log_dir: string;
  last_error: string | null;
}
