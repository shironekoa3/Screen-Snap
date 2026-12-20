/** 使用统计页面共用的格式化与配色工具 */

/** 秒 → 中文时长（或紧凑的 `2h 15m`） */
export function formatDuration(seconds: number, short = false): string {
  const sec = Math.max(0, Math.round(seconds));
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  if (short) {
    if (h > 0) return m > 0 ? `${h}h ${m}m` : `${h}h`;
    if (m > 0) return `${m}m`;
    return `${sec}s`;
  }
  if (h > 0) return m > 0 ? `${h} 小时 ${m} 分` : `${h} 小时`;
  if (m > 0) return `${m} 分钟`;
  return `${sec} 秒`;
}

/** 当天 0 点起的毫秒数 → `HH:MM` */
export function formatClockMs(ms: number): string {
  const totalMin = Math.floor(ms / 60000);
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
}

/** 当天 0 点起的毫秒数 → `HH:MM:SS` */
export function formatTimeMs(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const h = Math.floor(totalSec / 3600);
  const m = Math.floor((totalSec % 3600) / 60);
  const s = totalSec % 60;
  return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

/** 本地日期 → `YYYY-MM-DD` */
export function toISODate(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

/** 今天（本地时区） */
export function todayISO(): string {
  return toISODate(new Date());
}

/** 解析 `YYYY-MM-DD` 为本地日期对象 */
export function parseISODate(date: string): Date {
  const [y, m, d] = date.split('-').map(Number);
  return new Date(y, (m || 1) - 1, d || 1);
}

// 固定类别配色（与原型一致）；用户新增的类别按名称哈希从调色板取色
const FIXED_COLORS: Record<string, string> = {
  开发: '#28559c',
  沟通: '#10b981',
  浏览器: '#6366f1',
  办公: '#f59e0b',
  学习: '#14b8a6',
  设计: '#f97316',
  娱乐: '#ec4899',
  游戏: '#8b5cf6',
  系统: '#64748b',
  其他: '#94a3b8',
  未知: '#cbd5e1',
};

const FALLBACK_PALETTE = [
  '#0ea5e9',
  '#14b8a6',
  '#f97316',
  '#a855f7',
  '#84cc16',
  '#e11d48',
  '#0d9488',
  '#d97706',
  '#4f46e5',
  '#be123c',
];

export function categoryColor(category: string): string {
  const fixed = FIXED_COLORS[category];
  if (fixed) return fixed;
  let hash = 0;
  for (const ch of category) {
    hash = (hash * 31 + (ch.codePointAt(0) || 0)) >>> 0;
  }
  return FALLBACK_PALETTE[hash % FALLBACK_PALETTE.length];
}

/** 类别标签（小药丸）配色：类别色文字 + 同色 10% 淡底 */
export function categoryTagStyle(category: string): { color: string; backgroundColor: string } {
  const c = categoryColor(category);
  return { color: c, backgroundColor: `${c}1a` };
}
