<script setup lang="ts">
import { reactive, ref, watch, nextTick } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import type { ExcludeRule, UsageConfig, UsageRule } from '../../types/usage';
import { categoryColor } from '../../utils/format';

type TabKey = 'categories' | 'rules' | 'exclude';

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

const draft = reactive<UsageConfig>({ categories: [], rules: [], exclude_rules: [] });
const activeTab = ref<TabKey>('rules');
const newCategory = ref('');
const error = ref<string | null>(null);
const hint = ref<string | null>(null);
const restoring = ref(false);
const listRef = ref<HTMLElement | null>(null);
const excludeListRef = ref<HTMLElement | null>(null);

function resetDraft() {
  const cfg = props.config;
  draft.categories = cfg ? [...cfg.categories] : [];
  draft.rules = cfg ? cfg.rules.map((r) => ({ ...r })) : [];
  draft.exclude_rules = cfg ? (cfg.exclude_rules || []).map((r) => ({ ...r })) : [];
  activeTab.value = 'rules';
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
  activeTab.value = 'rules';
  // 新规则插到列表最上面：添加按钮在顶部，新卡片就在眼前，且优先于后面的规则匹配
  draft.rules.unshift({
    match_process: '',
    match_title_contains: '',
    app_name: '',
    category: draft.categories[0] || '其他',
  });
  error.value = null;
  await nextTick();
  const first = listRef.value?.querySelector<HTMLElement>('.rule-card');
  if (first) {
    first.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    first.querySelector<HTMLInputElement>('input')?.focus();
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

async function addExclude() {
  activeTab.value = 'exclude';
  draft.exclude_rules.unshift({ match_process: '', match_title_contains: '' });
  error.value = null;
  await nextTick();
  const first = excludeListRef.value?.querySelector<HTMLElement>('.exclude-card');
  if (first) {
    first.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    first.querySelector<HTMLInputElement>('input')?.focus();
  }
}

function removeExclude(index: number) {
  draft.exclude_rules.splice(index, 1);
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
    draft.exclude_rules = (cfg.exclude_rules || []).map((r) => ({ ...r }));
    error.value = null;
    hint.value = `已填入内置默认规则（${cfg.rules.length} 条规则、${draft.exclude_rules.length} 条排除项：${draft.exclude_rules
      .map((e) => e.match_process || e.match_title_contains)
      .join('、')}），点击「保存并刷新」后生效`;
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
      activeTab.value = 'rules';
      return;
    }
    cleaned.push({
      match_process: proc,
      match_title_contains: title,
      app_name: app,
      category: r.category || '其他',
    });
  }
  const cleanedExclude: ExcludeRule[] = [];
  for (const e of draft.exclude_rules) {
    const proc = e.match_process.trim();
    const title = e.match_title_contains.trim();
    if (!proc && !title) continue; // 两个匹配条件都为空的排除项忽略
    cleanedExclude.push({ match_process: proc, match_title_contains: title });
  }
  error.value = null;
  hint.value = null;
  emit('save', {
    categories: [...draft.categories],
    rules: cleaned,
    exclude_rules: cleanedExclude,
  });
}
</script>

<template>
  <Teleport to="body">
    <transition name="modal">
      <div
        v-if="open"
        class="fixed inset-0 z-[70] bg-slate-900/45 flex items-center justify-center p-4"
        @click.self="emit('close')"
      >
        <div
          class="modal-panel bg-white rounded-2xl shadow-2xl w-[680px] max-w-[94vw] h-[min(720px,90vh)] flex flex-col overflow-hidden"
        >
        <!-- 标题 -->
        <div class="px-6 pt-5 pb-3 border-b border-slate-100 flex items-start justify-between gap-4">
          <div class="min-w-0">
            <h3 class="text-lg font-bold text-slate-800">应用规则</h3>
            <p class="mt-1 text-[13px] text-slate-600 leading-relaxed">
              对应程序目录下的
              <code class="text-xs bg-slate-100 px-1.5 py-0.5 rounded text-slate-700">usage_config.json</code>，按顺序匹配、第一条命中生效。增删改后点「保存并刷新」，统计会立即按新规则重新归类。
            </p>
          </div>
          <div class="flex items-center gap-2 flex-shrink-0">
            <button
              class="text-xs font-medium text-slate-600 hover:text-primary-700 hover:bg-primary-50 border border-slate-300 bg-white rounded-md px-2.5 py-1.5 transition-colors disabled:opacity-50"
              :disabled="restoring"
              title="把类别、规则列表与排除列表全部恢复为内置默认内容，保存后生效"
              @click="restoreBuiltin"
            >
              {{ restoring ? '读取中…' : '恢复默认规则' }}
            </button>
            <button
              class="w-8 h-8 rounded-lg text-slate-500 hover:text-slate-800 hover:bg-slate-100 flex items-center justify-center transition-colors"
              title="关闭"
              @click="emit('close')"
            >
              ✕
            </button>
          </div>
        </div>

        <!-- Tab -->
        <div class="px-6 flex gap-6 border-b border-slate-200 flex-shrink-0">
          <button
            class="pb-2.5 pt-3 text-sm font-medium border-b-2 -mb-px transition-colors"
            :class="
              activeTab === 'categories'
                ? 'text-primary-700 border-primary-500'
                : 'text-slate-500 border-transparent hover:text-slate-700'
            "
            @click="activeTab = 'categories'"
          >
            类别
            <span class="ml-1 text-xs opacity-70">{{ draft.categories.length }}</span>
          </button>
          <button
            class="pb-2.5 pt-3 text-sm font-medium border-b-2 -mb-px transition-colors"
            :class="
              activeTab === 'rules'
                ? 'text-primary-700 border-primary-500'
                : 'text-slate-500 border-transparent hover:text-slate-700'
            "
            @click="activeTab = 'rules'"
          >
            规则列表
            <span class="ml-1 text-xs opacity-70">{{ draft.rules.length }}</span>
          </button>
          <button
            class="pb-2.5 pt-3 text-sm font-medium border-b-2 -mb-px transition-colors"
            :class="
              activeTab === 'exclude'
                ? 'text-primary-700 border-primary-500'
                : 'text-slate-500 border-transparent hover:text-slate-700'
            "
            @click="activeTab = 'exclude'"
          >
            排除列表
            <span class="ml-1 text-xs opacity-70">{{ draft.exclude_rules.length }}</span>
          </button>
        </div>

        <!-- 内容区 -->
        <div class="flex-1 overflow-y-auto px-6 py-4 bg-slate-100/60">
          <!-- 类别 -->
          <template v-if="activeTab === 'categories'">
            <p class="text-xs text-slate-600 mb-3 leading-relaxed">
              类别用于规则归类与统计展示，「其他」「未知」为保留类别，不可删除。
            </p>
            <div class="flex gap-2 mb-4">
              <input
                v-model="newCategory"
                class="flex-1 h-9 border border-slate-300 rounded-lg px-3 text-[13px] text-slate-800 bg-white placeholder-slate-400 focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                placeholder="新增类别，如「学习」"
                @keydown.enter="addCategory"
              />
              <button
                class="px-4 h-9 rounded-lg border border-slate-300 bg-white text-[13px] font-medium text-slate-700 shadow-sm hover:bg-slate-50 hover:text-slate-900 transition-colors"
                @click="addCategory"
              >
                添加
              </button>
            </div>
            <div class="flex flex-wrap gap-2">
              <span
                v-for="c in draft.categories"
                :key="c"
                class="inline-flex items-center gap-1.5 text-[13px] font-medium text-slate-800 bg-white border border-slate-300 px-2.5 py-1 rounded-full shadow-sm"
              >
                <i class="w-2 h-2 rounded-full inline-block" :style="{ background: categoryColor(c) }"></i>
                {{ c }}
                <button
                  v-if="c !== '其他' && c !== '未知'"
                  class="text-slate-500 hover:text-red-600 leading-none ml-0.5 text-sm"
                  title="删除类别"
                  @click="removeCategory(c)"
                >
                  ×
                </button>
              </span>
            </div>
          </template>

          <!-- 规则列表 -->
          <template v-else-if="activeTab === 'rules'">
            <div class="flex items-center justify-between gap-2 mb-3">
              <p class="text-xs text-slate-600">
                自上而下依次匹配，第一条命中生效
              </p>
            </div>

            <button
              class="w-full mb-3 bg-white/70 border border-dashed border-slate-400 rounded-lg py-2.5 text-[13px] font-medium text-slate-700 hover:border-primary-500 hover:text-primary-700 hover:bg-primary-50 transition-colors"
              @click="addRule"
            >
              ＋ 新增规则
            </button>

            <div ref="listRef" class="flex flex-col gap-2.5">
              <div
                v-for="(r, i) in draft.rules"
                :key="i"
                class="rule-card bg-white border border-slate-300 rounded-xl shadow-sm overflow-hidden transition-colors hover:border-slate-400"
              >
                <!-- 卡片头部：序号 + 概览 + 操作 -->
                <div class="flex items-center gap-2 px-3 py-2 bg-slate-50 border-b border-slate-200">
                  <span
                    class="inline-flex items-center justify-center min-w-[28px] h-[22px] px-1.5 rounded-md bg-primary-50 border border-primary-100 text-primary-700 text-xs font-semibold tabular-nums flex-shrink-0"
                  >
                    #{{ i + 1 }}
                  </span>
                  <span class="text-xs text-slate-600 truncate">
                    <template v-if="r.match_process || r.match_title_contains">
                      <span class="font-semibold text-slate-800">{{ r.match_process || `标题含「${r.match_title_contains}」` }}</span>
                      <template v-if="r.match_process && r.match_title_contains">
                        <span class="text-slate-400"> + </span>
                        <span class="font-semibold text-slate-800">「{{ r.match_title_contains }}」</span>
                      </template>
                      <span class="text-slate-400 mx-1">→</span>
                      <span>{{ r.app_name || '未填应用名' }}</span>
                      <span v-if="r.category" class="text-slate-500"> · {{ r.category }}</span>
                    </template>
                    <template v-else>新规则：进程名或标题至少填一个</template>
                  </span>
                  <span class="ml-auto flex items-center gap-0.5 flex-shrink-0">
                    <button
                      class="w-7 h-7 rounded-md text-sm text-slate-500 hover:bg-white hover:text-slate-800 border border-transparent hover:border-slate-300 disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:border-transparent transition-colors"
                      title="上移"
                      :disabled="i === 0"
                      @click="moveRule(i, -1)"
                    >
                      ↑
                    </button>
                    <button
                      class="w-7 h-7 rounded-md text-sm text-slate-500 hover:bg-white hover:text-slate-800 border border-transparent hover:border-slate-300 disabled:opacity-30 disabled:hover:bg-transparent disabled:hover:border-transparent transition-colors"
                      title="下移"
                      :disabled="i === draft.rules.length - 1"
                      @click="moveRule(i, 1)"
                    >
                      ↓
                    </button>
                    <button
                      class="w-7 h-7 rounded-md text-sm text-slate-500 hover:bg-red-50 hover:text-red-600 border border-transparent hover:border-red-200 transition-colors"
                      title="删除规则"
                      @click="removeRule(i)"
                    >
                      ✕
                    </button>
                  </span>
                </div>

                <!-- 卡片内容：匹配条件 / 归类结果 -->
                <div class="px-3 py-3 grid grid-cols-2 gap-x-3 gap-y-2.5">
                  <label class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium text-slate-600">进程名 <span class="font-normal text-slate-500">（精确匹配，可留空）</span></span>
                    <input
                      v-model="r.match_process"
                      class="h-9 w-full border border-slate-300 rounded-lg px-2.5 text-[13px] text-slate-900 bg-white placeholder-slate-400 focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                      placeholder="如 Code.exe"
                    />
                  </label>
                  <label class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium text-slate-600">标题包含 <span class="font-normal text-slate-500">（子串匹配，可留空）</span></span>
                    <input
                      v-model="r.match_title_contains"
                      class="h-9 w-full border border-slate-300 rounded-lg px-2.5 text-[13px] text-slate-900 bg-white placeholder-slate-400 focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                      placeholder="如 原神"
                    />
                  </label>
                  <div class="col-span-2 border-t border-dashed border-slate-200"></div>
                  <label class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium text-slate-600">应用显示名</span>
                    <input
                      v-model="r.app_name"
                      class="h-9 w-full border border-slate-300 rounded-lg px-2.5 text-[13px] text-slate-900 bg-white placeholder-slate-400 focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                      placeholder="如 VS Code"
                    />
                  </label>
                  <label class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium text-slate-600">类别</span>
                    <select
                      v-model="r.category"
                      class="h-9 w-full border border-slate-300 rounded-lg px-2 text-[13px] text-slate-900 bg-white focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                    >
                      <option v-for="c in categoryOptions(r)" :key="c" :value="c">{{ c }}</option>
                    </select>
                  </label>
                </div>
              </div>
            </div>

            <p v-if="draft.rules.length === 0" class="text-[13px] text-slate-500 py-8 text-center">
              暂无规则，点击上方「＋ 新增规则」添加
            </p>
          </template>

          <!-- 排除列表 -->
          <template v-else>
            <p class="text-xs text-slate-600 mb-3 leading-relaxed">
              命中排除条件的行不计入时长，也不进入排行、时间线、热力图等统计；CSV 仍照常记录。匹配语义与规则相同。
            </p>

            <button
              class="w-full mb-3 bg-white/70 border border-dashed border-slate-400 rounded-lg py-2.5 text-[13px] font-medium text-slate-700 hover:border-primary-500 hover:text-primary-700 hover:bg-primary-50 transition-colors"
              @click="addExclude"
            >
              ＋ 添加排除项
            </button>

            <div ref="excludeListRef" class="flex flex-col gap-2.5">
              <div
                v-for="(e, i) in draft.exclude_rules"
                :key="i"
                class="exclude-card bg-white border border-slate-300 rounded-xl shadow-sm overflow-hidden transition-colors hover:border-slate-400"
              >
                <div class="flex items-center gap-2 px-3 py-2 bg-amber-50/70 border-b border-slate-200">
                  <span
                    class="inline-flex items-center justify-center min-w-[28px] h-[22px] px-1.5 rounded-md bg-amber-100 border border-amber-200 text-amber-800 text-xs font-semibold tabular-nums flex-shrink-0"
                  >
                    #{{ i + 1 }}
                  </span>
                  <span class="text-xs text-slate-600 truncate">
                    <template v-if="e.match_process || e.match_title_contains">
                      <span class="font-semibold text-slate-800">{{ e.match_process || `标题含「${e.match_title_contains}」` }}</span>
                      <template v-if="e.match_process && e.match_title_contains">
                        <span class="text-slate-400"> + </span>
                        <span class="font-semibold text-slate-800">「{{ e.match_title_contains }}」</span>
                      </template>
                      <span class="text-amber-700 ml-1.5">将被排除</span>
                    </template>
                    <template v-else>新排除项：进程名或标题至少填一个</template>
                  </span>
                  <button
                    class="ml-auto w-7 h-7 rounded-md text-sm text-slate-500 hover:bg-red-50 hover:text-red-600 border border-transparent hover:border-red-200 flex-shrink-0 transition-colors"
                    title="删除排除项"
                    @click="removeExclude(i)"
                  >
                    ✕
                  </button>
                </div>
                <div class="px-3 py-3 grid grid-cols-2 gap-x-3 gap-y-2.5">
                  <label class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium text-slate-600">进程名 <span class="font-normal text-slate-500">（精确匹配，可留空）</span></span>
                    <input
                      v-model="e.match_process"
                      class="h-9 w-full border border-slate-300 rounded-lg px-2.5 text-[13px] text-slate-900 bg-white placeholder-slate-400 focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                      placeholder="如 explorer.exe"
                    />
                  </label>
                  <label class="flex flex-col gap-1 min-w-0">
                    <span class="text-xs font-medium text-slate-600">标题包含 <span class="font-normal text-slate-500">（子串匹配，可留空）</span></span>
                    <input
                      v-model="e.match_title_contains"
                      class="h-9 w-full border border-slate-300 rounded-lg px-2.5 text-[13px] text-slate-900 bg-white placeholder-slate-400 focus:outline-none focus:border-primary-500 focus:ring-2 focus:ring-primary-500/15 min-w-0"
                      placeholder="如 广告"
                    />
                  </label>
                </div>
              </div>
              <p v-if="draft.exclude_rules.length === 0" class="text-[13px] text-slate-500 py-8 text-center">
                暂无排除项，当前所有程序都会计入统计
              </p>
            </div>
          </template>
        </div>

        <!-- 底部 -->
        <div class="px-6 py-3.5 border-t border-slate-100 flex items-center gap-3 flex-shrink-0">
          <div class="flex-1 min-w-0 text-xs leading-relaxed">
            <p v-if="error || saveError" class="text-red-600">{{ error || saveError }}</p>
            <p v-else-if="hint" class="text-primary-700">{{ hint }}</p>
            <p v-else class="text-slate-500">修改只保存在草稿中，点击「保存并刷新」才会写入文件</p>
          </div>
          <button class="btn-ghost flex-shrink-0" @click="emit('close')">取消</button>
          <button class="btn-primary flex-shrink-0" :disabled="saving" @click="onSave">
            {{ saving ? '保存中…' : '保存并刷新' }}
          </button>
        </div>
        </div>
      </div>
    </transition>
  </Teleport>
</template>
