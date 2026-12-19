<script setup lang="ts">
import { computed, reactive, ref } from 'vue';
import type { TimelineSegment, UsageShot } from '../../types/usage';
import {
  categoryColor,
  formatClockMs,
  formatDuration,
  formatTimeMs,
} from '../../utils/format';

const props = defineProps<{
  segments: TimelineSegment[];
  shots: UsageShot[];
}>();

const emit = defineEmits<{
  (e: 'open-shot', shots: UsageShot[], index: number): void;
}>();

const DAY_MS = 86_400_000;

type Hover =
  | { kind: 'seg'; seg: TimelineSegment; count: number }
  | { kind: 'shot'; shot: UsageShot }
  | { kind: 'gap'; startMs: number; endMs: number };

const hover = ref<Hover | null>(null);
const tipPos = reactive({ x: 0, y: 0 });

const gaps = computed(() => {
  const out: { startMs: number; endMs: number }[] = [];
  let cursor = 0;
  for (const s of props.segments) {
    if (s.start_ms > cursor) out.push({ startMs: cursor, endMs: s.start_ms });
    cursor = Math.max(cursor, s.end_ms);
  }
  if (cursor < DAY_MS) out.push({ startMs: cursor, endMs: DAY_MS });
  return out;
});

const usedCategories = computed(() => [...new Set(props.segments.map((s) => s.category))]);

const hourTicks = [0, 3, 6, 9, 12, 15, 18, 21, 24];

function pct(ms: number): string {
  return ((ms / DAY_MS) * 100).toFixed(4) + '%';
}

function shotsInSeg(seg: TimelineSegment): UsageShot[] {
  return props.shots.filter((s) => s.time_ms >= seg.start_ms && s.time_ms < seg.end_ms);
}

function moveTip(e: MouseEvent) {
  tipPos.x = Math.max(8, Math.min(e.clientX + 12, window.innerWidth - 300));
  tipPos.y = Math.max(8, e.clientY - 96);
}

function enterSeg(seg: TimelineSegment, e: MouseEvent) {
  hover.value = { kind: 'seg', seg, count: shotsInSeg(seg).length };
  moveTip(e);
}

function enterShot(shot: UsageShot, e: MouseEvent) {
  hover.value = { kind: 'shot', shot };
  moveTip(e);
}

function enterGap(startMs: number, endMs: number, e: MouseEvent) {
  hover.value = { kind: 'gap', startMs, endMs };
  moveTip(e);
}

function onSegClick(seg: TimelineSegment) {
  const list = shotsInSeg(seg);
  if (list.length > 0) emit('open-shot', list, 0);
}
</script>

<template>
  <div class="bg-white border border-slate-200 rounded-xl px-5 py-[18px] mb-3.5 shadow-[0_1px_2px_rgba(15,23,42,.04)]">
    <div class="flex items-center justify-between mb-3.5">
      <h3 class="text-[13.5px] font-semibold text-slate-700">当日时间线</h3>
      <span class="text-[11.5px] text-slate-400">0:00 — 24:00，悬停查看详情，点击查看截图</span>
    </div>

    <div v-if="segments.length === 0" class="py-10 text-center text-[12px] text-slate-400">
      当日暂无窗口记录
    </div>

    <template v-else>
      <div class="relative pt-[22px] pb-5" @mouseleave="hover = null">
        <div class="relative h-[46px] bg-slate-50 rounded-lg border border-slate-100 overflow-hidden">
          <!-- 整点网格 -->
          <div class="absolute inset-0 pointer-events-none">
            <i
              v-for="h in 23"
              :key="h"
              class="absolute top-0 bottom-0 w-px bg-slate-100"
              :style="{ left: (h / 24) * 100 + '%' }"
            ></i>
          </div>

          <!-- 未记录区间（斜纹） -->
          <div
            v-for="g in gaps"
            :key="g.startMs"
            class="absolute top-0 bottom-0 opacity-80"
            style="background: repeating-linear-gradient(135deg, #f1f5f9 0 6px, #e2e8f0 6px 7px)"
            :style="{ left: pct(g.startMs), width: pct(g.endMs - g.startMs) }"
            @mouseenter="enterGap(g.startMs, g.endMs, $event)"
            @mousemove="moveTip"
          ></div>

          <!-- 时段色块 -->
          <div
            v-for="(seg, i) in segments"
            :key="i"
            class="absolute top-[5px] bottom-[5px] rounded cursor-pointer transition-all duration-150 hover:brightness-110 hover:scale-y-105 z-[2]"
            :style="{
              left: pct(seg.start_ms),
              width: pct(Math.max(1, seg.end_ms - seg.start_ms)),
              minWidth: '2px',
              background: categoryColor(seg.category),
            }"
            @mouseenter="enterSeg(seg, $event)"
            @mousemove="moveTip"
            @click="onSegClick(seg)"
          ></div>

          <!-- 截图打点 -->
          <i
            v-for="(sh, i) in shots"
            :key="sh.filepath"
            class="absolute top-1/2 w-1.5 h-1.5 -mt-[3px] -ml-[3px] rounded-full bg-white shadow-[0_0_0_1.5px_rgba(15,23,42,.28)] cursor-pointer z-[3] hover:scale-150 transition-transform"
            :style="{ left: pct(sh.time_ms) }"
            @mouseenter="enterShot(sh, $event)"
            @mousemove="moveTip"
            @click="emit('open-shot', shots, i)"
          ></i>
        </div>

        <div class="relative h-4 mt-1.5">
          <span
            v-for="h in hourTicks"
            :key="h"
            class="absolute text-[10px] text-slate-400 tabular-nums"
            :class="h === 0 ? '' : h === 24 ? '-translate-x-full' : '-translate-x-1/2'"
            :style="{ left: (h / 24) * 100 + '%' }"
          >
            {{ h }}:00
          </span>
        </div>
      </div>

      <div class="flex flex-wrap gap-x-3.5 gap-y-2.5 mt-3">
        <span
          v-for="c in usedCategories"
          :key="c"
          class="inline-flex items-center gap-1.5 text-[11px] text-slate-500"
        >
          <i class="w-2 h-2 rounded-[2px] inline-block" :style="{ background: categoryColor(c) }"></i>
          {{ c }}
        </span>
        <span class="inline-flex items-center gap-1.5 text-[11px] text-slate-500">
          <i
            class="w-2 h-2 rounded-[2px] inline-block"
            style="background: repeating-linear-gradient(135deg, #f1f5f9 0 3px, #cbd5e1 3px 4px)"
          ></i>
          未记录
        </span>
        <span class="inline-flex items-center gap-1.5 text-[11px] text-slate-500">
          <i class="w-1.5 h-1.5 rounded-full bg-white shadow-[0_0_0_1.5px_rgba(15,23,42,.28)] inline-block"></i>
          截图打点（点击查看）
        </span>
      </div>
    </template>

    <!-- 悬停提示 -->
    <Teleport to="body">
      <div
        v-if="hover"
        class="fixed z-[300] pointer-events-none bg-slate-900 text-white text-[11.5px] leading-[1.5] px-2.5 py-2 rounded-lg shadow-xl max-w-[280px]"
        :style="{ left: tipPos.x + 'px', top: tipPos.y + 'px' }"
      >
        <template v-if="hover.kind === 'seg'">
          <div class="font-semibold flex items-center gap-1.5 mb-0.5">
            <i
              class="w-[7px] h-[7px] rounded-full inline-block flex-shrink-0"
              :style="{ background: categoryColor(hover.seg.category) }"
            ></i>
            {{ hover.seg.app }}
          </div>
          <div class="text-slate-300">
            {{ formatClockMs(hover.seg.start_ms) }} – {{ formatClockMs(hover.seg.end_ms) }}
            · {{ formatDuration((hover.seg.end_ms - hover.seg.start_ms) / 1000) }}
          </div>
          <div v-if="hover.seg.title" class="text-slate-400 text-[11px] mt-0.5 break-all">
            {{ hover.seg.title }}
          </div>
          <div class="text-slate-400 text-[11px] mt-0.5">
            含 {{ hover.count }} 张截图 · 点击查看
          </div>
        </template>

        <template v-else-if="hover.kind === 'shot'">
          <div class="font-semibold flex items-center gap-1.5 mb-0.5">
            <i class="w-[7px] h-[7px] rounded-full bg-white inline-block flex-shrink-0"></i>
            截图 · {{ formatTimeMs(hover.shot.time_ms) }}
          </div>
          <div class="text-slate-300">{{ hover.shot.app }}</div>
          <div class="text-slate-400 text-[11px] mt-0.5">点击查看大图与 OCR 文字</div>
        </template>

        <template v-else>
          <div class="font-semibold flex items-center gap-1.5 mb-0.5">
            <i class="w-[7px] h-[7px] rounded-full bg-slate-400 inline-block flex-shrink-0"></i>
            未记录
          </div>
          <div class="text-slate-300">
            {{ formatClockMs(hover.startMs) }} – {{ formatClockMs(hover.endMs) }}
          </div>
          <div class="text-slate-400 text-[11px] mt-0.5">定时截图未运行或未采集到数据</div>
        </template>
      </div>
    </Teleport>
  </div>
</template>
