<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from 'vue';
import { useUsageStore } from '../stores/usage';
import type { UsageConfig, UsageRange, UsageShot } from '../types/usage';
import ScreenshotLightbox from '../components/ScreenshotLightbox.vue';
import UsageToolbar from '../components/usage/UsageToolbar.vue';
import UsageStatCards from '../components/usage/UsageStatCards.vue';
import UsageRanking from '../components/usage/UsageRanking.vue';
import UsageDonut from '../components/usage/UsageDonut.vue';
import UsageTimeline from '../components/usage/UsageTimeline.vue';
import UsageTrend from '../components/usage/UsageTrend.vue';
import UsageHeatmap from '../components/usage/UsageHeatmap.vue';
import UsageRulesDrawer from '../components/usage/UsageRulesDrawer.vue';

const store = useUsageStore();

const rulesOpen = ref(false);
const toast = ref('');
let toastTimer: ReturnType<typeof setTimeout> | null = null;

function showToast(msg: string) {
  toast.value = msg;
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    toast.value = '';
    toastTimer = null;
  }, 2200);
}

// ── 灯箱：与历史截图页共用 ScreenshotLightbox，这里额外传窗口信息 ──
const lightboxShots = ref<UsageShot[]>([]);
const lightboxCurrent = ref<string | null>(null);
const lightboxItems = computed(() => lightboxShots.value.map((s) => s.filepath));
const lightboxWindowInfo = computed(() => {
  const cur = lightboxShots.value.find((s) => s.filepath === lightboxCurrent.value);
  if (!cur) return null;
  return { process: cur.process, title: cur.title };
});

function openShot(shots: UsageShot[], index: number) {
  if (!shots.length) return;
  lightboxShots.value = shots;
  const safeIdx = Math.max(0, Math.min(index, shots.length - 1));
  lightboxCurrent.value = shots[safeIdx].filepath;
}

async function onSaveRules(config: UsageConfig) {
  const ok = await store.saveConfig(config);
  if (ok) {
    rulesOpen.value = false;
    showToast('规则已保存，统计已刷新');
  }
}

function onRange(value: UsageRange) {
  store.setRange(value);
}

async function onRefresh() {
  await store.loadData();
  showToast('已刷新');
}

onMounted(async () => {
  await store.loadAll();
});

// App.vue 用 <keep-alive> 缓存了页面：首次挂载也会触发 onActivated，跳过第一次
let activatedOnce = false;
onActivated(async () => {
  if (!activatedOnce) {
    activatedOnce = true;
    return;
  }
  await store.loadData();
});
</script>

<template>
  <div class="p-4 lg:p-8 max-w-[1280px] mx-auto min-w-0">
    <!-- Page header -->
    <div class="flex items-start justify-between gap-4 mb-[18px]">
      <div>
        <h2 class="text-2xl font-bold text-slate-800">使用统计</h2>
        <p class="mt-1 text-[12.5px] text-slate-500">基于前台窗口记录的使用时长统计</p>
      </div>
      <div class="flex gap-2 flex-shrink-0">
        <button class="btn-ghost text-xs" @click="rulesOpen = true">
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 6V4m0 2a2 2 0 100 4m0-4a2 2 0 110 4m-6 8a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4m6 6v10m6-2a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4" />
          </svg>
          应用规则
        </button>
        <button class="btn-ghost text-xs" title="刷新数据" @click="onRefresh">
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
          </svg>
          刷新
        </button>
      </div>
    </div>

    <!-- 工具栏 -->
    <UsageToolbar
      :range="store.range"
      :anchor="store.anchor"
      :status="store.status"
      @update:range="onRange"
      @shift="store.shiftAnchor"
      @today="store.goToday()"
      @refresh="onRefresh"
    />

    <!-- 提示条：未运行 / 错误 -->
    <div
      v-if="store.status && !store.status.recording"
      class="mb-3.5 px-3.5 py-2.5 rounded-lg bg-amber-50 border border-amber-200 text-[12px] text-amber-800 flex items-center gap-2"
    >
      <svg class="w-4 h-4 flex-shrink-0" fill="none" stroke="currentColor" viewBox="0 0 24 24">
        <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M12 9v4m0 4h.01M10.29 3.86L1.82 18a2 2 0 001.71 3h16.94a2 2 0 001.71-3L13.71 3.86a2 2 0 00-3.42 0z" />
      </svg>
      定时截图未运行，窗口记录已暂停；请先在控制台点击「开始定时截图」。已有历史统计仍可查看。
    </div>
    <div
      v-if="store.status?.last_error || store.error"
      class="mb-3.5 px-3.5 py-2.5 rounded-lg bg-red-50 border border-red-200 text-[12px] text-red-700"
    >
      {{ store.status?.last_error || store.error }}
    </div>

    <!-- 概览卡片 -->
    <UsageStatCards :summary="store.summary" :range="store.range" :loading="store.loading" />

    <!-- 应用排行 + 类别占比 -->
    <div class="grid grid-cols-1 lg:grid-cols-[minmax(0,1.85fr)_minmax(0,1fr)] gap-3 mb-3.5 items-stretch">
      <UsageRanking
        :apps="store.summary?.by_app ?? []"
        :range="store.range"
        :loading="store.loading"
        @open-shot="openShot"
      />
      <UsageDonut
        :categories="store.summary?.by_category ?? []"
        :total-secs="store.summary?.total_secs ?? 0"
      />
    </div>

    <!-- 日视图：时间线 -->
    <UsageTimeline
      v-if="store.range === 'day'"
      :segments="store.timeline"
      :shots="store.dayShots"
      @open-shot="openShot"
    />

    <!-- 周/月视图：趋势 + 热力图 -->
    <template v-else>
      <UsageTrend
        :by-day="store.summary?.by_day ?? []"
        :range="store.range"
        :anchor="store.anchor"
      />
      <UsageHeatmap :grid="store.heatmap" :range="store.range" />
    </template>

    <p class="mt-3 text-[11.5px] text-slate-400">
      数据来自 <code class="text-[11px] bg-slate-100 px-1 py-px rounded">window_logs/YYYY-MM-DD.csv</code>，
      应用名与类别由 <code class="text-[11px] bg-slate-100 px-1 py-px rounded">usage_config.json</code> 决定。
    </p>

    <!-- 共享截图灯箱（传入窗口信息，显示进程与标题） -->
    <ScreenshotLightbox
      v-model:current="lightboxCurrent"
      :items="lightboxItems"
      :window-info="lightboxWindowInfo"
    />

    <!-- 规则抽屉 -->
    <UsageRulesDrawer
      :open="rulesOpen"
      :config="store.config"
      :saving="store.savingConfig"
      :save-error="store.error"
      @close="rulesOpen = false"
      @save="onSaveRules"
    />

    <!-- 轻提示 -->
    <transition name="fade">
      <div
        v-if="toast"
        class="fixed bottom-7 left-1/2 -translate-x-1/2 z-[120] bg-slate-900/90 text-white text-xs px-4 py-2 rounded-lg shadow-lg"
      >
        {{ toast }}
      </div>
    </transition>
  </div>
</template>
