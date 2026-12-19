<script setup lang="ts">
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { useImageCache } from '../composables/useImageCache';

const props = defineProps<{
  /** 当前列表里的全部截图路径（用于翻页与底部胶片条） */
  items: string[];
  /** 当前打开的截图路径；null 表示不显示 */
  current: string | null;
  /** 可选窗口信息：传入就显示「进程 / 窗口标题」，不传就不显示 */
  windowInfo?: { process?: string; title?: string } | null;
}>();

const emit = defineEmits<{
  (e: 'update:current', value: string | null): void;
  (e: 'deleted', filepath: string): void;
}>();

const { thumbs, loadThumb, loadFull } = useImageCache();

const image = ref<string | null>(null);
const ocrText = ref('');
const ocrBusy = ref(false);
const copyLabel = ref('复制文字');
const confirmTarget = ref<string | null>(null);
const filmstripRef = ref<HTMLElement | null>(null);

let copyTimer: ReturnType<typeof setTimeout> | null = null;

const currentIndex = computed(() =>
  props.current ? props.items.indexOf(props.current) : -1
);

const showWinInfo = computed(() => {
  const w = props.windowInfo;
  return !!(w && ((w.process && w.process.trim()) || (w.title && w.title.trim())));
});

function getFilename(path: string): string {
  return path.split(/[/\\]/).pop() || path;
}

/** 胶片条上的短时间：14-30-25-412.jpg → 14:30:25 */
function formatShotTime(path: string): string {
  const base = getFilename(path).replace(/\.(png|jpg|jpeg)$/i, '');
  const parts = base.split('-');
  return parts.length >= 3 ? parts.slice(0, 3).join(':') : base;
}

async function loadCurrent(filepath: string | null) {
  if (!filepath) {
    image.value = null;
    ocrText.value = '';
    ocrBusy.value = false;
    copyLabel.value = '复制文字';
    return;
  }

  // 先用缩略图占位，原图加载完再替换，避免开灯箱时白屏
  image.value = thumbs[filepath] || null;
  ocrText.value = '';
  copyLabel.value = '复制文字';
  if (!thumbs[filepath]) loadThumb(filepath);

  const [url, text] = await Promise.all([
    loadFull(filepath),
    invoke<string | null>('get_ocr_text', { filepath }).catch(() => null),
  ]);
  // 用户可能已经翻到别的图，别把旧结果写回来
  if (props.current !== filepath) return;
  image.value = url || thumbs[filepath] || null;
  ocrText.value = text || '';
}

watch(
  () => props.current,
  (path) => {
    loadCurrent(path);
    if (path) scrollActiveIntoView();
  },
  { immediate: true }
);

async function scrollActiveIntoView() {
  await nextTick();
  const active = filmstripRef.value?.querySelector<HTMLElement>('[data-active="true"]');
  active?.scrollIntoView({ behavior: 'smooth', inline: 'center', block: 'nearest' });
}

function close() {
  confirmTarget.value = null;
  emit('update:current', null);
}

function goPrev() {
  const idx = currentIndex.value;
  if (idx > 0) emit('update:current', props.items[idx - 1]);
}

function goNext() {
  const idx = currentIndex.value;
  if (idx >= 0 && idx < props.items.length - 1) emit('update:current', props.items[idx + 1]);
}

function select(path: string) {
  if (path !== props.current) emit('update:current', path);
}

/** 复制识别结果：优先 Clipboard API，失败时退回 execCommand */
async function copyOcrText() {
  const text = ocrText.value;
  if (!text) return;

  let ok = false;
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      ok = true;
    }
  } catch {
    // 落到下面的兜底方案
  }

  if (!ok) {
    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      ok = document.execCommand('copy');
      document.body.removeChild(ta);
    } catch {
      ok = false;
    }
  }

  copyLabel.value = ok ? '已复制' : '复制失败';
  if (copyTimer) clearTimeout(copyTimer);
  copyTimer = setTimeout(() => {
    copyLabel.value = '复制文字';
    copyTimer = null;
  }, 1500);
}

/** 手动重跑识别（旧截图没有识别结果时也能补上） */
async function reocr() {
  const path = props.current;
  if (!path || ocrBusy.value) return;

  ocrBusy.value = true;
  try {
    const text = await invoke<string>('reocr_screenshot', { filepath: path });
    if (props.current === path) ocrText.value = text;
  } catch (e) {
    console.error('重新识别失败:', e);
  } finally {
    ocrBusy.value = false;
  }
}

/** 在资源管理器里定位这张截图 */
async function revealFile() {
  const path = props.current;
  if (!path) return;
  try {
    await invoke('reveal_screenshot', { filepath: path });
  } catch (e) {
    console.error('打开目录失败:', e);
  }
}

function requestDelete(path: string | null) {
  if (path) confirmTarget.value = path;
}

async function confirmDelete() {
  const filepath = confirmTarget.value;
  confirmTarget.value = null;
  if (!filepath) return;
  try {
    await invoke('delete_screenshot', { filepath });
    emit('deleted', filepath);
    if (props.current === filepath) emit('update:current', null);
  } catch (e) {
    console.error('删除失败:', e);
  }
}

function onKeydown(e: KeyboardEvent) {
  if (!props.current || confirmTarget.value) return;
  if (e.key === 'Escape') {
    close();
  } else if (e.key === 'ArrowLeft') {
    goPrev();
  } else if (e.key === 'ArrowRight') {
    goNext();
  }
}

onMounted(() => {
  document.addEventListener('keydown', onKeydown);
});

onUnmounted(() => {
  document.removeEventListener('keydown', onKeydown);
  if (copyTimer) clearTimeout(copyTimer);
});
</script>

<template>
  <Teleport to="body">
    <transition name="modal">
      <div
        v-if="current"
        class="fixed inset-0 z-50 bg-slate-950/80 flex items-center justify-center p-4 lg:p-8"
      >
        <div
          class="modal-panel w-full max-w-[1060px] h-[min(680px,90vh)] bg-white rounded-2xl overflow-hidden shadow-2xl flex flex-col"
        >
          <!-- 标题栏：图片名 -->
          <div
            class="h-12 flex-shrink-0 flex items-center gap-2.5 px-4 border-b border-slate-200 bg-slate-50"
          >
            <span class="w-2.5 h-2.5 rounded-full bg-primary-500 flex-shrink-0"></span>
            <span class="text-[13px] font-semibold text-slate-800 truncate">
              {{ getFilename(current) }}
            </span>
            <span v-if="ocrBusy" class="text-[11px] text-slate-400 flex-shrink-0">
              识别中…
            </span>
            <button
              class="ml-auto w-7 h-7 flex items-center justify-center rounded-md text-slate-500 hover:bg-slate-200 hover:text-slate-800 transition-colors flex-shrink-0"
              title="关闭 (Esc)"
              @click="close"
            >
              <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
              </svg>
            </button>
          </div>

          <div class="flex-1 flex flex-col lg:flex-row min-h-0">
            <!-- 左侧：原图预览 -->
            <div class="relative flex-1 min-h-0 bg-slate-900 flex items-center justify-center p-4 lg:p-6">
              <button
                class="absolute left-3 top-1/2 -translate-y-1/2 z-10 w-9 h-9 rounded-full bg-white/90 hover:bg-white text-slate-700 shadow-lg flex items-center justify-center transition-all disabled:opacity-25 disabled:cursor-not-allowed disabled:hover:bg-white/90"
                :disabled="currentIndex <= 0"
                title="上一张 (←)"
                @click.stop="goPrev"
              >
                <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" />
                </svg>
              </button>

              <img
                v-if="image"
                :src="image"
                alt="预览"
                class="max-w-full max-h-full object-contain rounded-lg shadow-2xl select-none"
                draggable="false"
              />
              <svg
                v-else
                class="w-8 h-8 text-slate-600 animate-spin"
                fill="none"
                viewBox="0 0 24 24"
              >
                <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
                <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4z"></path>
              </svg>

              <button
                class="absolute right-3 top-1/2 -translate-y-1/2 z-10 w-9 h-9 rounded-full bg-white/90 hover:bg-white text-slate-700 shadow-lg flex items-center justify-center transition-all disabled:opacity-25 disabled:cursor-not-allowed disabled:hover:bg-white/90"
                :disabled="currentIndex >= items.length - 1"
                title="下一张 (→)"
                @click.stop="goNext"
              >
                <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                  <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" />
                </svg>
              </button>

              <span
                v-if="currentIndex >= 0"
                class="absolute bottom-3 left-1/2 -translate-x-1/2 text-[11px] text-slate-300 bg-slate-950/60 px-2.5 py-0.5 rounded-full tabular-nums pointer-events-none"
              >
                {{ currentIndex + 1 }} / {{ items.length }}
              </span>
            </div>

            <!-- 右侧：可选窗口信息 + OCR 识别结果 + 操作按钮 -->
            <aside
              class="w-full lg:w-[300px] flex-shrink-0 flex flex-col min-h-0 max-h-[45%] lg:max-h-none border-t lg:border-t-0 lg:border-l border-slate-200 bg-white"
            >
              <!-- 窗口进程 / 标题：传入就显示，不传入整块隐藏（历史截图页不传） -->
              <div
                v-if="showWinInfo"
                class="mx-4 mt-4 flex-shrink-0 bg-white border border-slate-200 rounded-[9px] px-2.5 py-2.5 flex flex-col gap-1.5"
              >
                <div class="text-[10.5px] font-semibold text-slate-400 uppercase tracking-wider">
                  窗口信息
                </div>
                <div
                  v-if="windowInfo?.process"
                  class="flex items-start gap-2 text-[11.5px] leading-relaxed"
                >
                  <span class="w-[52px] flex-shrink-0 text-slate-400 text-[10.5px] leading-[1.65]">进程</span>
                  <span class="text-slate-700 break-all min-w-0">{{ windowInfo.process }}</span>
                </div>
                <div
                  v-if="windowInfo?.title"
                  class="flex items-start gap-2 text-[11.5px] leading-relaxed"
                >
                  <span class="w-[52px] flex-shrink-0 text-slate-400 text-[10.5px] leading-[1.65]">窗口标题</span>
                  <span class="text-slate-700 break-all min-w-0">{{ windowInfo.title }}</span>
                </div>
              </div>

              <div class="p-4 pb-3 flex items-center justify-between gap-2 flex-shrink-0">
                <h4 class="text-[11px] font-semibold text-slate-400 uppercase tracking-wider">
                  OCR 识别文字
                </h4>
                <button
                  class="text-[11px] font-medium text-primary-600 hover:text-primary-700 disabled:opacity-40 disabled:hover:text-primary-600 transition-colors"
                  :disabled="ocrBusy"
                  @click.stop="reocr"
                >
                  {{ ocrBusy ? '识别中…' : '重新识别' }}
                </button>
              </div>

              <div
                class="mx-4 mb-3 flex-1 min-h-0 overflow-y-auto rounded-[9px] border border-slate-100 bg-slate-50 p-3 text-[12.5px] leading-[1.75] text-slate-600 whitespace-pre-wrap break-words"
              >
                <template v-if="ocrText">{{ ocrText }}</template>
                <span v-else class="text-slate-400">
                  {{ ocrBusy ? '正在识别…' : '暂无识别文字，可点「重新识别」' }}
                </span>
              </div>

              <div class="px-4 pb-4 flex items-center justify-end gap-2 flex-shrink-0">
                <button
                  class="px-3 py-1.5 rounded-lg border border-slate-200 text-xs font-medium text-slate-600 hover:bg-slate-100 hover:text-slate-800 transition-colors disabled:opacity-40 disabled:cursor-not-allowed disabled:hover:bg-transparent"
                  :disabled="!ocrText"
                  @click.stop="copyOcrText"
                >
                  {{ copyLabel }}
                </button>
                <button
                  class="px-3 py-1.5 rounded-lg border border-slate-200 text-xs font-medium text-slate-600 hover:bg-slate-100 hover:text-slate-800 transition-colors"
                  @click.stop="revealFile"
                >
                  打开目录
                </button>
                <button
                  class="px-3 py-1.5 rounded-lg border border-red-100 text-xs font-medium text-red-500 hover:bg-red-50 hover:text-red-600 transition-colors"
                  @click.stop="requestDelete(current)"
                >
                  删除
                </button>
              </div>
            </aside>
          </div>

          <!-- 底部胶片条：当前列表的缩略图，点击切换 -->
          <div
            ref="filmstripRef"
            class="flex-shrink-0 flex items-center gap-1.5 px-3 py-2 border-t border-slate-200 bg-slate-50 overflow-x-auto"
          >
            <button
              v-for="item in items"
              :key="item"
              class="flex-shrink-0 w-[74px] rounded-[7px] overflow-hidden border-2 bg-white transition-all duration-150"
              :class="
                item === current
                  ? 'border-primary-500 opacity-100'
                  : 'border-transparent opacity-60 hover:opacity-100'
              "
              :data-active="item === current ? 'true' : 'false'"
              :title="getFilename(item)"
              @click.stop="select(item)"
            >
              <div class="h-[40px] bg-slate-200 overflow-hidden">
                <img
                  v-if="thumbs[item]"
                  :src="thumbs[item]"
                  alt=""
                  class="w-full h-full object-cover"
                  draggable="false"
                />
              </div>
              <div class="text-[9px] text-center py-0.5 text-slate-500 tabular-nums">
                {{ formatShotTime(item) }}
              </div>
            </button>
          </div>
        </div>
      </div>
    </transition>
  </Teleport>

  <!-- 删除确认 -->
  <Teleport to="body">
    <transition name="modal">
      <div
        v-if="confirmTarget"
        class="fixed inset-0 z-[60] bg-black/40 flex items-center justify-center p-4"
        @click.self="confirmTarget = null"
      >
        <div class="card modal-panel w-full max-w-sm p-5">
          <h3 class="text-base font-semibold text-slate-800 mb-2">
            删除这张截图？
          </h3>
          <p class="text-sm text-slate-500 mb-1 break-all">
            {{ getFilename(confirmTarget) }}
          </p>
          <p class="text-xs text-slate-400 mb-5">
            文件、缩略图与识别文字会一起删除，无法恢复。
          </p>
          <div class="flex justify-end gap-2">
            <button class="btn-ghost" @click="confirmTarget = null">取消</button>
            <button class="btn-danger" @click="confirmDelete">删除</button>
          </div>
        </div>
      </div>
    </transition>
  </Teleport>
</template>
