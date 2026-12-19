<script setup lang="ts">
import { reactive, ref, watch, nextTick } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import type { UsageConfig, UsageRule } from '../../types/usage';
import { categoryColor } from '../../utils/format';

const props = defineProps<{
  open: boolean;
  config: UsageConfig | null;
  saving: boolean;
  saveError?: string | null;
}>();

const emit = defineEmits<{
  (e: 'close'): void;
  (e: 'save', config: UsageConfig): void;
}>();

const draft = reactive<UsageConfig>({ categories: [], rules: [] });
const newCategory = ref('');
const error = ref<string | null>(null);
const hint = ref<string | null>(null);
const restoring = ref(false);
const listRef = ref<HTMLElement | null>(null);

function resetDraft() {
  const cfg = props.config;
  draft.categories = cfg ? [...cfg.categories] : [];
  draft.rules = cfg ? cfg.rules.map((r) => ({ ...r })) : [];
  newCategory.value = '';
  error.value = null;
  hint.value = null;
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) resetDraft();
  }
);

watch(
  () => props.config,
  () => {
    if (props.open) resetDraft();
  }
);

function addCategory() {
  const name = newCategory.value.trim();
  if (!name) return;
  if (name === '未知' || name === '其他') {
    error.value = '「其他」「未知」为保留类别';
    return;
  }
  if (draft.categories.includes(name)) {
    error.value = `类别「${name}」已存在`;
    return;
  }
  draft.categories.push(name);
  newCategory.value = '';
  error.value = null;
}

function removeCategory(name: string) {
  if (name === '其他' || name === '未知') return;
  draft.categories = draft.categories.filter((c) => c !== name);
  error.value = null;
}

function categoryOptions(rule: UsageRule): string[] {
  const list = [...draft.categories];
  if (!list.includes('其他')) list.push('其他');
  if (rule.category && !list.includes(rule.category)) list.push(rule.category);
  return list;
}

async function addRule() {
  draft.rules.push({
    match_process: '',
    match_title_contains: '',
    app_name: '',
    category: draft.categories[0] || '其他',
  });
  error.value = null;
  await nextTick();
  const cards = listRef.value?.querySelectorAll<HTMLElement>('.rule-card');
  const last = cards && cards[cards.length - 1];
  if (last) {
    last.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    last.querySelector<HTMLInputElement>('input')?.focus();
  }
}

function removeRule(index: number) {
  draft.rules.splice(index, 1);
  error.value = null;
}

function moveRule(index: number, dir: -1 | 1) {
  const j = index + dir;
  if (j < 0 || j >= draft.rules.length) return;
  const tmp = draft.rules[index];
  draft.rules[index] = draft.rules[j];
  draft.rules[j] = tmp;
  error.value = null;
}

/** 把内置默认规则填入当前草稿（只改草稿，仍需点「保存并刷新」才写入文件） */
async function restoreBuiltin() {
  if (restoring.value) return;
  restoring.value = true;
  try {
    const cfg = await invoke<UsageConfig>('get_builtin_usage_config');
    draft.categories = [...cfg.categories];
    draft.rules = cfg.rules.map((r) => ({ ...r }));
    error.value = null;
    hint.value = `已填入内置默认规则（${cfg.rules.length} 条），点击「保存并刷新」后生效`;
  } catch (e) {
    console.error('读取内置默认规则失败:', e);
    error.value = `读取内置默认规则失败: ${e}`;
  } finally {
    restoring.value = false;
  }
}

function onSave() {
  const cleaned: UsageRule[] = [];
  for (let i = 0; i < draft.rules.length; i++) {
    const r = draft.rules[i];
    const proc = r.match_process.trim();
    const title = r.match_title_contains.trim();
    const app = r.app_name.trim();
    if (!proc && !title) continue; // 两个匹配条件都为空的规则忽略
    if (!app) {
      error.value = `第 ${i + 1} 条规则缺少「应用显示名」`;
      return;
    }
    cleaned.push({
      match_process: proc,
      match_title_contains: title,
      app_name: app,
      category: r.category || '其他',
    });
  }
  error.value = null;
  hint.value = null;
  emit('save', { categories: [...draft.categories], rules: cleaned });
}
</script>

<template>
  <div>
    <!-- 遮罩 -->
    <div
      class="fixed inset-0 z-40 bg-slate-900/35 transition-opacity duration-200"
      :class="open ? 'opacity-100 pointer-events-auto' : 'opacity-0 pointer-events-none'"
      @click="emit('close')"
    ></div>

    <!-- 抽屉 -->
    <aside
      class="fixed top-0 right-0 bottom-0 z-50 w-[460px] max-w-[92vw] bg-white shadow-[-12px_0_40px_rgba(15,23,42,.18)] flex flex-col transition-transform duration-300 ease-out"
      :class="open ? 'translate-x-0' : 'translate-x-full'"
    >
      <div class="px-5 pt-[18px] pb-3.5 border-b border-slate-100">
        <h3 class="text-[15px] font-bold text-slate-800">应用规则</h3>
        <p class="mt-1 text-[11.5px] text-slate-500 leading-relaxed">
          对应程序目录下的 <code class="text-[11px] bg-slate-100 px-1.5 py-px rounded text-slate-600">usage_config.json</code>，按顺序匹配、第一条命中生效。在这里增删改规则或类别后点「保存并刷新」，统计会立即按新规则重新归类。
        </p>
      </div>

      <div class="flex-1 overflow-y-auto px-5 py-4">
        <p class="text-[11px] font-semibold text-slate-400 uppercase tracking-wider mb-2">类别</p>
        <div class="flex flex-wrap gap-1.5 mb-3">
          <span
            v-for="c in draft.categories"
            :key="c"
            class="inline-flex items-center gap-1.5 text-[11.5px] text-slate-600 bg-slate-50 border border-slate-200 px-2 py-1 rounded-full"
          >
            <i class="w-[7px] h-[7px] rounded-full inline-block" :style="{ background: categoryColor(c) }"></i>
            {{ c }}
            <button
              v-if="c !== '其他' && c !== '未知'"
              class="text-slate-400 hover:text-red-500 leading-none ml-0.5"
              title="删除类别"
              @click="removeCategory(c)"
            >
              ×
            </button>
          </span>
        </div>
        <div class="flex gap-1.5 mb-4">
          <input
            v-model="newCategory"
            class="flex-1 h-8 border border-slate-200 rounded-md px-2.5 text-xs text-slate-700 bg-white focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
            placeholder="新增类别，如「学习」"
            @keydown.enter="addCategory"
          />
          <button
            class="px-3 h-8 rounded-lg border border-slate-200 bg-white text-xs font-medium text-slate-600 hover:bg-slate-100 hover:text-slate-800 transition-colors"
            @click="addCategory"
          >
            添加
          </button>
        </div>

        <div class="flex items-center justify-between gap-2 mb-2">
          <p class="text-[11px] font-semibold text-slate-400 uppercase tracking-wider">
            规则列表（自上而下依次匹配，第一条命中生效）
          </p>
          <button
            class="text-[11px] text-slate-500 hover:text-primary-600 hover:bg-primary-50 border border-slate-200 rounded-md px-2 py-0.5 flex-shrink-0 transition-colors disabled:opacity-50"
            :disabled="restoring"
            title="用内置的常用应用规则替换当前草稿，保存后生效"
            @click="restoreBuiltin"
          >
            {{ restoring ? '读取中…' : '恢复默认规则' }}
          </button>
        </div>

        <div ref="listRef" class="flex flex-col gap-2">
          <div
            v-for="(r, i) in draft.rules"
            :key="i"
            class="rule-card border border-slate-200 rounded-[10px] px-2.5 py-2.5 bg-white"
          >
            <div class="flex items-center gap-1.5 mb-2">
              <span class="text-[10.5px] text-slate-400 tabular-nums w-[18px] flex-shrink-0">#{{ i + 1 }}</span>
              <span class="text-[10.5px] text-slate-400 truncate">
                {{ r.match_process || r.match_title_contains ? '匹配条件' : '新规则：进程名或标题至少填一个' }}
              </span>
              <span class="ml-auto flex items-center gap-0.5 flex-shrink-0">
                <button
                  class="w-6 h-6 rounded-md text-xs text-slate-400 hover:bg-slate-100 hover:text-slate-700 disabled:opacity-30 disabled:hover:bg-transparent transition-colors"
                  title="上移"
                  :disabled="i === 0"
                  @click="moveRule(i, -1)"
                >
                  ↑
                </button>
                <button
                  class="w-6 h-6 rounded-md text-xs text-slate-400 hover:bg-slate-100 hover:text-slate-700 disabled:opacity-30 disabled:hover:bg-transparent transition-colors"
                  title="下移"
                  :disabled="i === draft.rules.length - 1"
                  @click="moveRule(i, 1)"
                >
                  ↓
                </button>
                <button
                  class="w-6 h-6 rounded-md text-xs text-slate-400 hover:bg-red-50 hover:text-red-600 transition-colors"
                  title="删除规则"
                  @click="removeRule(i)"
                >
                  ✕
                </button>
              </span>
            </div>

            <div class="grid grid-cols-2 gap-1.5">
              <label class="flex flex-col gap-1 min-w-0">
                <span class="text-[10px] text-slate-400 pl-px">进程名（精确匹配，可留空）</span>
                <input
                  v-model="r.match_process"
                  class="h-7 w-full border border-slate-200 rounded-md px-2 text-xs text-slate-700 bg-white focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                  placeholder="如 Code.exe"
                />
              </label>
              <label class="flex flex-col gap-1 min-w-0">
                <span class="text-[10px] text-slate-400 pl-px">标题包含（子串匹配，可留空）</span>
                <input
                  v-model="r.match_title_contains"
                  class="h-7 w-full border border-slate-200 rounded-md px-2 text-xs text-slate-700 bg-white focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                  placeholder="如 原神"
                />
              </label>
              <label class="flex flex-col gap-1 min-w-0">
                <span class="text-[10px] text-slate-400 pl-px">应用显示名</span>
                <input
                  v-model="r.app_name"
                  class="h-7 w-full border border-slate-200 rounded-md px-2 text-xs text-slate-700 bg-white focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                  placeholder="如 VS Code"
                />
              </label>
              <label class="flex flex-col gap-1 min-w-0">
                <span class="text-[10px] text-slate-400 pl-px">类别</span>
                <select
                  v-model="r.category"
                  class="h-7 w-full border border-slate-200 rounded-md px-1.5 text-xs text-slate-700 bg-white focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                >
                  <option v-for="c in categoryOptions(r)" :key="c" :value="c">{{ c }}</option>
                </select>
              </label>
            </div>
          </div>
        </div>

        <button
          class="w-full mt-2.5 border border-dashed border-slate-300 rounded-[9px] py-2 text-xs text-slate-500 hover:border-primary-500 hover:text-primary-600 hover:bg-primary-50 transition-colors"
          @click="addRule"
        >
          ＋ 新增规则
        </button>

        <div
          v-if="error || saveError"
          class="mt-2.5 text-[11.5px] text-red-600 bg-red-50 border border-red-200 px-2.5 py-1.5 rounded-[7px]"
        >
          {{ error || saveError }}
        </div>
        <div
          v-else-if="hint"
          class="mt-2.5 text-[11.5px] text-primary-700 bg-primary-50 border border-primary-100 px-2.5 py-1.5 rounded-[7px]"
        >
          {{ hint }}
        </div>

        <div class="mt-3.5 px-3 py-2.5 bg-slate-50 border border-dashed border-slate-200 rounded-lg text-[11.5px] text-slate-500 leading-relaxed">
          也可以直接用文本编辑器修改 <code class="text-[11px] bg-white px-1 rounded">usage_config.json</code>。首次启动时文件里会预置一批常用应用的规则，之后完全以文件内容为准；没有规则命中时：有进程名显示进程名本身、类别「其他」；没有进程名显示「未知」。
        </div>
      </div>

      <div class="px-5 py-3 border-t border-slate-100 flex justify-end gap-2">
        <button class="btn-ghost" @click="emit('close')">取消</button>
        <button class="btn-primary" :disabled="saving" @click="onSave">
          {{ saving ? '保存中…' : '保存并刷新' }}
        </button>
      </div>
    </aside>
  </div>
</template>
