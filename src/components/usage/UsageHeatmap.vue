<script setup lang="ts">
import { computed } from 'vue';
import { formatDuration } from '../../utils/format';

const props = defineProps<{
  /** 7 行（周一=0）× 24 列，单位为秒 */
  grid: number[][] | null;
  range: 'week' | 'month';
}>();

const DAY_NAMES = ['周一', '周二', '周三', '周四', '周五', '周六', '周日'];

const normalized = computed<number[][]>(() => {
  const g = props.grid;
  if (!g || g.length !== 7) return Array.from({ length: 7 }, () => Array(24).fill(0));
  return g.map((row) => (row.length === 24 ? row : [...row, ...Array(24 - row.length).fill(0)].slice(0, 24)));
});

const maxValue = computed(() => {
  let max = 0;
  for (const row of normalized.value) for (const v of row) if (v > max) max = v;
  return max;
});

function cellStyle(v: number): Record<string, string> {
  if (v <= 0) return { background: '#f1f5f9' };
  const ratio = maxValue.value > 0 ? v / maxValue.value : 0;
  const alpha = (0.12 + ratio * 0.82).toFixed(2);
  return { background: `rgba(40, 85, 156, ${alpha})` };
}

function cellTitle(dayIdx: number, hour: number, v: number): string {
  const hh = String(hour).padStart(2, '0');
  const next = String(hour + 1).padStart(2, '0');
  return `${DAY_NAMES[dayIdx]} ${hh}:00–${next}:00 · ${v > 0 ? '累计 ' + formatDuration(v) : '无记录'}`;
}
</script>

<template>
  <div class="bg-white border border-slate-200 rounded-xl px-5 py-[18px] mb-3.5 shadow-[0_1px_2px_rgba(15,23,42,.04)]">
    <div class="flex items-center justify-between mb-3.5">
      <h3 class="text-[13.5px] font-semibold text-slate-700">活跃时段热力图</h3>
      <span class="text-[11.5px] text-slate-400">
        {{ range === 'week' ? '本周' : '本月' }} · 颜色越深表示该时段累计使用越久
      </span>
    </div>

    <div class="overflow-x-auto pb-0.5">
      <div
        class="grid gap-[3px] min-w-[560px]"
        style="grid-template-columns: 34px repeat(24, minmax(14px, 1fr))"
      >
        <!-- 表头小时刻度 -->
        <div></div>
        <div
          v-for="h in 24"
          :key="'t' + h"
          class="text-[10px] text-slate-400 text-center tabular-nums"
        >
          {{ (h - 1) % 3 === 0 ? h - 1 : '' }}
        </div>

        <!-- 每天一行 -->
        <template v-for="(row, d) in normalized" :key="'d' + d">
          <div class="text-[10px] text-slate-400 flex items-center">{{ DAY_NAMES[d] }}</div>
          <div
            v-for="(v, h) in row"
            :key="h"
            class="h-5 rounded cursor-default transition-transform duration-100 hover:scale-125 hover:outline hover:outline-1 hover:outline-slate-700"
            :style="cellStyle(v)"
            :title="cellTitle(d, h, v)"
          ></div>
        </template>
      </div>
    </div>

    <div class="flex items-center justify-end gap-1.5 mt-2 text-[10.5px] text-slate-400">
      <span>少</span>
      <i class="w-3 h-3 rounded-[3px]" style="background: #f1f5f9"></i>
      <i class="w-3 h-3 rounded-[3px]" style="background: rgba(40, 85, 156, 0.22)"></i>
      <i class="w-3 h-3 rounded-[3px]" style="background: rgba(40, 85, 156, 0.45)"></i>
      <i class="w-3 h-3 rounded-[3px]" style="background: rgba(40, 85, 156, 0.68)"></i>
      <i class="w-3 h-3 rounded-[3px]" style="background: rgba(40, 85, 156, 0.9)"></i>
      <span>多</span>
    </div>
  </div>
</template>
