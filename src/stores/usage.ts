import { defineStore } from 'pinia';
import { invoke } from '@tauri-apps/api/core';
import type {
  TimelineSegment,
  UsageConfig,
  UsageRange,
  UsageShot,
  UsageStatus,
  UsageSummary,
} from '../types/usage';
import { parseISODate, toISODate, todayISO } from '../utils/format';

interface UsageState {
  range: UsageRange;
  anchor: string;
  summary: UsageSummary | null;
  timeline: TimelineSegment[];
  heatmap: number[][] | null;
  /** 当前锚定日期的全部截图（时间线打点、时段灯箱用） */
  dayShots: UsageShot[];
  /** 应用排行展开时的截图条缓存，key = range:anchor:app */
  appShots: Record<string, UsageShot[]>;
  config: UsageConfig | null;
  status: UsageStatus | null;
  loading: boolean;
  extrasLoading: boolean;
  savingConfig: boolean;
  error: string | null;
}

export const useUsageStore = defineStore('usage', {
  state: (): UsageState => ({
    range: 'day',
    anchor: todayISO(),
    summary: null,
    timeline: [],
    heatmap: null,
    dayShots: [],
    appShots: {},
    config: null,
    status: null,
    loading: false,
    extrasLoading: false,
    savingConfig: false,
    error: null,
  }),

  actions: {
    appShotKey(app: string): string {
      return `${this.range}:${this.anchor}:${app}`;
    },

    /** 首次进入页面：状态、配置、统计一起加载 */
    async loadAll() {
      this.error = null;
      await Promise.all([this.loadStatus(), this.loadConfig()]);
      await this.loadData();
    },

    /** 重新拉取当前范围的汇总 + 时间线/热力图/截图 */
    async loadData() {
      this.loading = true;
      this.appShots = {};
      try {
        this.summary = await invoke<UsageSummary>('get_usage_summary', {
          range: this.range,
          anchor: this.anchor,
        });
        this.error = null;
      } catch (e) {
        console.error('加载使用统计失败:', e);
        this.error = String(e);
      } finally {
        this.loading = false;
      }
      await this.loadExtras();
      await this.loadStatus();
    },

    async loadExtras() {
      this.extrasLoading = true;
      try {
        if (this.range === 'day') {
          const [timeline, shots] = await Promise.all([
            invoke<TimelineSegment[]>('get_usage_timeline', { date: this.anchor }),
            invoke<UsageShot[]>('get_usage_shots', {
              range: 'day',
              anchor: this.anchor,
              app: null,
            }),
          ]);
          this.timeline = timeline;
          this.dayShots = shots;
          this.heatmap = null;
        } else {
          this.timeline = [];
          this.dayShots = [];
          this.heatmap = await invoke<number[][]>('get_usage_heatmap', {
            range: this.range,
            anchor: this.anchor,
          });
        }
      } catch (e) {
        console.error('加载统计明细失败:', e);
        this.error = String(e);
      } finally {
        this.extrasLoading = false;
      }
    },

    async loadStatus() {
      try {
        this.status = await invoke<UsageStatus>('get_usage_status');
      } catch (e) {
        console.error('读取统计状态失败:', e);
      }
    },

    async loadConfig() {
      try {
        this.config = await invoke<UsageConfig>('get_usage_config');
      } catch (e) {
        console.error('读取使用规则配置失败:', e);
      }
    },

    /** 保存规则配置并重新归类；成功返回 true */
    async saveConfig(config: UsageConfig): Promise<boolean> {
      this.savingConfig = true;
      try {
        this.config = await invoke<UsageConfig>('save_usage_config', { config });
        await this.loadData();
        return true;
      } catch (e) {
        console.error('保存使用规则失败:', e);
        this.error = String(e);
        return false;
      } finally {
        this.savingConfig = false;
      }
    },

    /** 按需加载某应用在当前范围内的截图（带缓存） */
    async loadAppShots(app: string, force = false): Promise<UsageShot[]> {
      const key = this.appShotKey(app);
      if (!force && this.appShots[key]) return this.appShots[key];
      try {
        const shots = await invoke<UsageShot[]>('get_usage_shots', {
          range: this.range,
          anchor: this.anchor,
          app,
        });
        this.appShots = { ...this.appShots, [key]: shots };
        return shots;
      } catch (e) {
        console.error('加载应用截图失败:', e);
        return [];
      }
    },

    getAppShots(app: string): UsageShot[] {
      return this.appShots[this.appShotKey(app)] || [];
    },

    async setRange(range: UsageRange) {
      if (this.range === range) return;
      this.range = range;
      await this.loadData();
    },

    async shiftAnchor(dir: -1 | 1) {
      const d = parseISODate(this.anchor);
      if (this.range === 'day') {
        d.setDate(d.getDate() + dir);
      } else if (this.range === 'week') {
        d.setDate(d.getDate() + dir * 7);
      } else {
        d.setDate(1);
        d.setMonth(d.getMonth() + dir);
      }
      this.anchor = toISODate(d);
      await this.loadData();
    },

    async goToday() {
      this.anchor = todayISO();
      await this.loadData();
    },
  },
});
