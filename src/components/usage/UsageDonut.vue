<script setup lang="ts">
import { computed } from 'vue';
import type { CategoryUsage } from '../../types/usage';
import { categoryColor, formatDuration } from '../../utils/format';

const props = defineProps<{
  categories: CategoryUsage[];
  totalSecs: number;
}>();

const RADIUS = 15.9155;
const CIRC = 2 * Math.PI * RADIUS;

/** 每个类别的圆环分段：dasharray + dashoffset */
const arcs = computed(() => {
  const total = props.totalSecs || 1;
  let offset = 0;
  return props.categories.map((c) => {
    const len = (c.seconds / total) * CIRC;
    const arc = {
      category: c.category,
      color: categoryColor(c.category),
      dasharray: `${len} ${CIRC - len}`,
      dashoffset: -offset,
    };
    offset += len;
    return arc;
  });
});
</script>

<template>
  <div class="bg-white border border-slate-200 rounded-xl px-5 py-[18px] shadow-[0_1px_2px_rgba(15,23,42,.04)]">
    <div class="flex items-center justify-between mb-3.5">
      <h3 class="text-[13.5px] font-semibold text-slate-700">类别占比</h3>
      <span class="text-[11.5px] text-slate-400">按使用时长</span>
    </div>

    <div v-if="categories.length === 0" class="py-12 text-center text-[12px] text-slate-400">
      暂无数据
    </div>

    <div v-else class="flex flex-col items-center gap-3">
      <div class="relative w-[152px] h-[152px]">
        <svg class="w-full h-full -rotate-90" viewBox="0 0 42 42">
          <circle
            r="15.9155"
            cx="21"
            cy="21"
            fill="transparent"
            stroke="#f1f5f9"
            stroke-width="5.5"
          />
          <circle
            v-for="a in arcs"
            :key="a.category"
            r="15.9155"
            cx="21"
            cy="21"
            fill="transparent"
            :stroke="a.color"
            stroke-width="5.5"
            :stroke-dasharray="a.dasharray"
            :stroke-dashoffset="a.dashoffset"
            class="transition-all duration-500"
          >
            <title>{{ a.category }} · {{ formatDuration(categories.find((c) => c.category === a.category)?.seconds ?? 0) }}</title>
          </circle>
        </svg>
        <div class="absolute inset-0 flex flex-col items-center justify-center">
          <span class="text-[17px] font-bold text-slate-800 tracking-[-0.01em]">
            {{ formatDuration(totalSecs, true) }}
          </span>
          <span class="text-[10.5px] text-slate-400 mt-0.5">记录总时长</span>
        </div>
      </div>

      <div class="w-full flex flex-col gap-1 mt-0.5">
        <div
          v-for="c in categories"
          :key="c.category"
          class="flex items-center gap-2 text-xs py-0.5"
        >
          <span
            class="w-2 h-2 rounded-[2px] flex-shrink-0"
            :style="{ background: categoryColor(c.category) }"
          ></span>
          <span class="text-slate-600">{{ c.category }}</span>
          <span class="ml-auto text-slate-500 tabular-nums">{{ formatDuration(c.seconds) }}</span>
          <span class="w-[42px] text-right text-slate-400 tabular-nums text-[11.5px]">
            {{ c.percent.toFixed(1) }}%
          </span>
        </div>
      </div>
    </div>
  </div>
</template>
