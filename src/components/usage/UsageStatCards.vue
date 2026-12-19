<script setup lang="ts">
import { computed } from 'vue';
import type { UsageRange, UsageSummary } from '../../types/usage';
import { formatDuration } from '../../utils/format';

const props = defineProps<{
  summary: UsageSummary | null;
  range: UsageRange;
  loading?: boolean;
}>();

interface Card {
  key: string;
  label: string;
  value: string;
  unit?: string;
  desc: string;
}

const cards = computed<Card[]>(() => {
  const s = props.summary;
  const total = s?.total_secs ?? 0;
  const apps = s?.by_app ?? [];
  const top = apps[0];
  const unknownPct = total > 0 ? ((s?.unknown_secs ?? 0) / total) * 100 : 0;

  const base: Card[] = [];
  if (props.range === 'day') {
    base.push({
      key: 'clock',
      label: '记录总时长',
      value: formatDuration(total),
      desc: `共 ${apps.length} 个应用`,
    });
    base.push({
      key: 'shot',
      label: '截图数量',
      value: String(s?.screenshot_count ?? 0),
      unit: '张',
      desc: '可在时间线打点查看',
    });
  } else {
    const days = s?.days ?? 0;
    const scope = props.range === 'week' ? '本周' : '本月';
    base.push({
      key: 'clock',
      label: '记录总时长',
      value: formatDuration(total),
      desc: `${scope}共 ${days} 天有记录`,
    });
    base.push({
      key: 'avg',
      label: '日均时长',
      value: formatDuration(days > 0 ? total / days : 0),
      desc: '按有记录天数计算',
    });
  }
  base.push({
    key: 'star',
    label: '最常用应用',
    value: top?.app ?? '—',
    desc: top ? `占比 ${top.percent.toFixed(1)}%` : '暂无记录',
  });
  base.push({
    key: 'help',
    label: '未识别占比',
    value: unknownPct.toFixed(1),
    unit: '%',
    desc: '可补充标题规则兜底',
  });
  return base;
});
</script>

<template>
  <div class="grid grid-cols-2 lg:grid-cols-4 gap-3 mb-3.5">
    <div
      v-for="c in cards"
      :key="c.key"
      class="relative overflow-hidden bg-white border border-slate-200 rounded-xl px-[18px] py-4 shadow-[0_1px_2px_rgba(15,23,42,.04)]"
    >
      <span class="absolute -right-3.5 -top-3.5 w-16 h-16 rounded-full bg-primary-50/80"></span>
      <div class="text-[11.5px] text-slate-500 flex items-center gap-1.5">
        <svg
          class="w-3.5 h-3.5 text-slate-400"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
          viewBox="0 0 24 24"
        >
          <template v-if="c.key === 'clock'">
            <circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />
          </template>
          <template v-else-if="c.key === 'shot'">
            <rect x="3" y="5" width="18" height="14" rx="2" /><path d="M21 15l-5-5L5 19" /><circle cx="8.5" cy="10" r="1.5" />
          </template>
          <template v-else-if="c.key === 'star'">
            <path d="M12 3l2.7 5.5 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.8 1-6.1L3.2 9.4l6.1-.9L12 3z" />
          </template>
          <template v-else-if="c.key === 'avg'">
            <path d="M4 19h16M7 16V9m5 7V5m5 11v-5" />
          </template>
          <template v-else>
            <circle cx="12" cy="12" r="9" /><path d="M9.5 9a2.5 2.5 0 115 .5c0 1.5-2.5 2-2.5 3.5" /><circle cx="12" cy="17" r=".6" fill="currentColor" />
          </template>
        </svg>
        {{ c.label }}
      </div>
      <div class="mt-2 text-[22px] font-bold text-slate-800 tracking-[-0.02em] leading-[1.15] truncate">
        <span :class="loading ? 'opacity-40' : ''">{{ c.value }}</span>
        <small v-if="c.unit" class="text-xs font-medium text-slate-400 ml-0.5">{{ c.unit }}</small>
      </div>
      <div class="mt-1.5 text-[11.5px] text-slate-400">{{ c.desc }}</div>
    </div>
  </div>
</template>
