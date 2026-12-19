<script setup lang="ts">
import { computed } from 'vue';
import type { DayUsage } from '../../types/usage';
import { formatDuration, parseISODate, toISODate, todayISO } from '../../utils/format';

const props = defineProps<{
  byDay: DayUsage[];
  range: 'week' | 'month';
  anchor: string;
}>();

interface Bar {
  date: string;
  label: string;
  seconds: number;
  isToday: boolean;
}

const WEEK_NAMES = ['周一', '周二', '周三', '周四', '周五', '周六', '周日'];

const bars = computed<Bar[]>(() => {
  const map = new Map(props.byDay.map((d) => [d.date, d.seconds]));
  const anchor = parseISODate(props.anchor);
  const today = todayISO();
  const out: Bar[] = [];

  if (props.range === 'week') {
    const dow = (anchor.getDay() + 6) % 7;
    const mon = new Date(anchor);
    mon.setDate(anchor.getDate() - dow);
    for (let i = 0; i < 7; i++) {
      const d = new Date(mon);
      d.setDate(mon.getDate() + i);
      const iso = toISODate(d);
      out.push({ date: iso, label: WEEK_NAMES[i], seconds: map.get(iso) ?? 0, isToday: iso === today });
    }
  } else {
    const y = anchor.getFullYear();
    const m = anchor.getMonth();
    const days = new Date(y, m + 1, 0).getDate();
    for (let day = 1; day <= days; day++) {
      const iso = toISODate(new Date(y, m, day));
      const isToday = iso === today;
      const showLabel = isToday || day === 1 || day % 5 === 0;
      out.push({
        date: iso,
        label: showLabel ? `${day}日` : '',
        seconds: map.get(iso) ?? 0,
        isToday,
      });
    }
  }
  return out;
});

const maxSeconds = computed(() => Math.max(1, ...bars.value.map((b) => b.seconds)));
const hasData = computed(() => bars.value.some((b) => b.seconds > 0));

function barHeight(sec: number): string {
  if (sec <= 0) return '0%';
  return Math.max(2, (sec / maxSeconds.value) * 100) + '%';
}
</script>

<template>
  <div class="bg-white border border-slate-200 rounded-xl px-5 py-[18px] mb-3.5 shadow-[0_1px_2px_rgba(15,23,42,.04)]">
    <div class="flex items-center justify-between mb-3.5">
      <h3 class="text-[13.5px] font-semibold text-slate-700">
        {{ range === 'week' ? '本周每日使用时长' : '本月每日使用时长' }}
      </h3>
      <span class="text-[11.5px] text-slate-400">单位：小时 · 悬停查看</span>
    </div>

    <div v-if="!hasData" class="py-12 text-center text-[12px] text-slate-400">
      当前范围暂无记录
    </div>

    <div v-else class="flex items-end gap-1.5 h-[150px] px-0.5 pt-2">
      <div
        v-for="b in bars"
        :key="b.date"
        class="flex-1 min-w-0 flex flex-col items-center justify-end h-full gap-1.5"
      >
        <div class="w-full flex-1 flex items-end justify-center">
          <div
            class="w-[62%] max-w-[30px] rounded-t-[5px] rounded-b-[2px] cursor-pointer transition-[height,background-color] duration-500 ease-out"
            :class="
              b.isToday
                ? 'bg-primary-600 hover:bg-primary-700'
                : 'bg-primary-200 hover:bg-primary-500'
            "
            :style="{ height: barHeight(b.seconds) }"
            :title="`${b.date} · ${b.seconds > 0 ? formatDuration(b.seconds) : '无记录'}`"
          ></div>
        </div>
        <div
          class="h-3.5 text-[10.5px] leading-[14px] whitespace-nowrap tabular-nums"
          :class="b.isToday ? 'text-primary-600 font-semibold' : 'text-slate-400'"
        >
          {{ b.label }}
        </div>
      </div>
    </div>
  </div>
</template>
