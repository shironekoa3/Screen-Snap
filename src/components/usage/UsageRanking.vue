<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import type { AppUsage, UsageRange, UsageShot } from '../../types/usage';
import { useUsageStore } from '../../stores/usage';
import { useImageCache } from '../../composables/useImageCache';
import { categoryColor, categoryTagStyle, formatDuration } from '../../utils/format';

const props = defineProps<{
  apps: AppUsage[];
  range: UsageRange;
  loading?: boolean;
}>();

const emit = defineEmits<{
  (e: 'open-shot', shots: UsageShot[], index: number): void;
}>();

const store = useUsageStore();
const { thumbs, loadThumb } = useImageCache();

/** 当前展开的应用名 */
const openApps = ref<Set<string>>(new Set());
/** 已经拉过截图的 key（区分“还没加载”和“加载了但为空”） */
const loadedKeys = ref<Set<string>>(new Set());

const maxSeconds = computed(() => Math.max(1, props.apps[0]?.seconds ?? 1));

function isOpen(app: string): boolean {
  return openApps.value.has(app);
}

function shotsOf(app: string): UsageShot[] {
  return store.getAppShots(app);
}

function isLoaded(app: string): boolean {
  return loadedKeys.value.has(store.appShotKey(app));
}

async function toggle(app: string) {
  const next = new Set(openApps.value);
  if (next.has(app)) {
    next.delete(app);
    openApps.value = next;
    return;
  }
  next.add(app);
  openApps.value = next;

  const key = store.appShotKey(app);
  if (loadedKeys.value.has(key)) return;
  const shots = await store.loadAppShots(app);
  shots.forEach((s) => {
    if (!thumbs[s.filepath]) loadThumb(s.filepath);
  });
  const done = new Set(loadedKeys.value);
  done.add(key);
  loadedKeys.value = done;
}

// 重新加载统计（切范围/日期、刷新、规则保存）后收起展开行并重置截图缓存标记
watch(
  () => store.summary,
  () => {
    openApps.value = new Set();
    loadedKeys.value = new Set();
  }
);
</script>

<template>
  <div class="bg-white border border-slate-200 rounded-xl px-5 py-[18px] shadow-[0_1px_2px_rgba(15,23,42,.04)]">
    <div class="flex items-center justify-between mb-3.5">
      <h3 class="text-[13.5px] font-semibold text-slate-700">应用排行</h3>
      <span class="text-[11.5px] text-slate-400">共 {{ apps.length }} 个应用 · 点击行展开明细</span>
    </div>

    <div class="max-h-[376px] overflow-y-auto overflow-x-hidden pr-1.5 -mr-1.5">
      <div v-if="loading && apps.length === 0" class="space-y-4 py-2">
        <div v-for="i in 6" :key="i" class="animate-pulse">
          <div class="h-3.5 bg-slate-100 rounded w-1/3 mb-2"></div>
          <div class="h-1.5 bg-slate-100 rounded-full"></div>
        </div>
      </div>

      <div
        v-else-if="apps.length === 0"
        class="py-12 text-center text-[12px] text-slate-400"
      >
        当前范围暂无窗口记录
      </div>

      <template v-else>
        <div v-for="(a, i) in apps" :key="a.app">
          <div
            class="py-[9px] cursor-pointer rounded-lg hover:bg-slate-50 transition-colors"
            @click="toggle(a.app)"
          >
            <div class="flex items-center gap-2 mb-1.5">
              <span class="w-[18px] text-center text-[11px] text-slate-400 tabular-nums flex-shrink-0">
                {{ i + 1 }}
              </span>
              <span
                class="w-2 h-2 rounded-full flex-shrink-0"
                :style="{ background: categoryColor(a.category) }"
              ></span>
              <span class="text-[13px] font-semibold text-slate-700 truncate">{{ a.app }}</span>
              <span class="text-[11px] text-slate-400 truncate hidden sm:inline">
                {{ a.process || '进程名不可用' }}
              </span>
              <span
                class="text-[10.5px] font-medium px-1.5 py-px rounded flex-shrink-0"
                :style="categoryTagStyle(a.category)"
              >
                {{ a.category }}
              </span>
              <span class="ml-auto text-[12.5px] font-semibold text-slate-700 tabular-nums whitespace-nowrap">
                {{ formatDuration(a.seconds) }}
              </span>
              <span class="w-11 text-right text-[11.5px] text-slate-400 tabular-nums flex-shrink-0">
                {{ a.percent.toFixed(1) }}%
              </span>
            </div>

            <div class="ml-[26px] h-1.5 bg-slate-100 rounded-full overflow-hidden">
              <div
                class="h-full rounded-full transition-[width] duration-500 ease-out"
                :style="{
                  width: Math.max(1.5, (a.seconds / maxSeconds) * 100) + '%',
                  background: categoryColor(a.category),
                }"
              ></div>
            </div>

            <!-- 展开明细 -->
            <div
              v-if="isOpen(a.app)"
              class="ml-[26px] mt-2 mb-0.5 px-2.5 py-2 bg-slate-50 border border-slate-100 rounded-lg text-[11.5px] text-slate-500 leading-relaxed"
              @click.stop
            >
              进程 <b class="text-slate-600 font-semibold">{{ a.process || '不可用' }}</b>

              <div v-if="shotsOf(a.app).length > 0" class="mt-2">
                <div class="text-[10.5px] text-slate-400 mb-1.5">
                  相关截图（{{ shotsOf(a.app).length }} 张）· 点击查看大图
                </div>
                <div class="flex gap-2 overflow-x-auto pb-0.5">
                  <button
                    v-for="(sh, si) in shotsOf(a.app)"
                    :key="sh.filepath"
                    class="flex-shrink-0 w-[92px] rounded-[7px] overflow-hidden border border-slate-200 bg-white hover:border-primary-400 hover:shadow-md transition-all text-left"
                    :title="`${sh.time_label} · ${sh.title || sh.app}`"
                    @click="emit('open-shot', shotsOf(a.app), si)"
                  >
                    <div class="h-[52px] bg-slate-100 overflow-hidden">
                      <img
                        v-if="thumbs[sh.filepath]"
                        :src="thumbs[sh.filepath]"
                        alt=""
                        class="w-full h-full object-cover"
                        draggable="false"
                      />
                    </div>
                    <div class="flex items-center justify-between px-1.5 py-1 text-[9.5px] text-slate-400 tabular-nums">
                      <span>{{ sh.time_label.slice(0, 8) }}</span>
                      <span>{{ range === 'day' ? '当天' : sh.date.slice(5) }}</span>
                    </div>
                  </button>
                </div>
              </div>
              <div v-else-if="isLoaded(a.app)" class="mt-1.5 text-[10.5px] text-slate-400">
                该应用暂无截图
              </div>
              <div v-else class="mt-1.5 text-[10.5px] text-slate-400">正在加载截图…</div>
            </div>
          </div>
        </div>
      </template>
    </div>
  </div>
</template>
