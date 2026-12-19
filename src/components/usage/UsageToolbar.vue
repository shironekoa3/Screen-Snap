<script setup lang="ts">
import { computed } from 'vue';
import type { UsageRange, UsageStatus } from '../../types/usage';
import { parseISODate, toISODate } from '../../utils/format';

const props = defineProps<{
  range: UsageRange;
  anchor: string;
  status: UsageStatus | null;
}>();

const emit = defineEmits<{
  (e: 'update:range', value: UsageRange): void;
  (e: 'shift', dir: -1 | 1): void;
  (e: 'today'): void;
  (e: 'refresh'): void;
}>();

const ranges: { value: UsageRange; label: string }[] = [
  { value: 'day', label: '日' },
  { value: 'week', label: '周' },
  { value: 'month', label: '月' },
];

const dateLabel = computed(() => {
  const dt = parseISODate(props.anchor);
  if (props.range === 'day') return props.anchor;
  if (props.range === 'week') {
    const dow = (dt.getDay() + 6) % 7; // 周一 = 0
    const mon = new Date(dt);
    mon.setDate(dt.getDate() - dow);
    const sun = new Date(mon);
    sun.setDate(mon.getDate() + 6);
    return `${toISODate(mon)} — ${toISODate(sun)}`;
  }
  return `${dt.getFullYear()} 年 ${dt.getMonth() + 1} 月`;
});
</script>

<template>
  <div class="flex items-center justify-between gap-3 flex-wrap mb-3.5">
    <div class="flex items-center gap-3">
      <div class="inline-flex bg-slate-100 p-[3px] rounded-[9px] gap-0.5">
        <button
          v-for="r in ranges"
          :key="r.value"
          class="px-4 py-1.5 rounded-[7px] text-[12.5px] font-medium transition-all duration-150"
          :class="
            range === r.value
              ? 'bg-white text-primary-600 font-semibold shadow-sm'
              : 'text-slate-500 hover:text-slate-700'
          "
          @click="emit('update:range', r.value)"
        >
          {{ r.label }}
        </button>
      </div>

      <div class="inline-flex items-center gap-0.5 bg-white border border-slate-200 rounded-[9px] p-0.5">
        <button
          class="w-7 h-7 flex items-center justify-center rounded-[7px] text-slate-500 hover:bg-slate-100 hover:text-slate-800 transition-colors"
          title="上一段"
          @click="emit('shift', -1)"
        >
          <svg width="14" height="14" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
          </svg>
        </button>
        <span class="px-2.5 text-[12.5px] font-semibold text-slate-700 min-w-[168px] text-center tabular-nums">
          {{ dateLabel }}
        </span>
        <button
          class="w-7 h-7 flex items-center justify-center rounded-[7px] text-slate-500 hover:bg-slate-100 hover:text-slate-800 transition-colors"
          title="下一段"
          @click="emit('shift', 1)"
        >
          <svg width="14" height="14" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
          </svg>
        </button>
        <button
          class="px-2 h-7 text-[11.5px] font-medium text-primary-600 hover:bg-primary-50 rounded-[7px] transition-colors"
          @click="emit('today')"
        >
          今天
        </button>
      </div>
    </div>

    <div class="flex items-center gap-2 text-[11.5px] text-slate-500">
      <span
        v-if="status?.recording"
        class="inline-flex items-center gap-1.5 bg-emerald-50 text-emerald-700 border border-emerald-200 px-2.5 py-1 rounded-full font-medium"
      >
        <i class="w-1.5 h-1.5 rounded-full bg-emerald-500 inline-block"></i>
        记录中
      </span>
      <span
        v-else
        class="inline-flex items-center gap-1.5 bg-slate-100 text-slate-500 border border-slate-200 px-2.5 py-1 rounded-full font-medium"
      >
        <i class="w-1.5 h-1.5 rounded-full bg-slate-400 inline-block"></i>
        未记录
      </span>
      <span>间隔 {{ status?.interval_secs ?? '—' }} 秒 · 随定时截图启停</span>
    </div>
  </div>
</template>
