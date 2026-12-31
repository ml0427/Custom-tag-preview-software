<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { onChange } from '../platform';
import {
  folderMode, listFolderModes, modeNames, setFolderMode,
  type EffectiveMode, type FolderSetting, type Mode,
} from '../folderPolicy';
import { pathKey } from '../utils/pathKey';
import AppIcon from './AppIcon.vue';

const props = defineProps<{ selectedPath: string | null }>();
const descriptions: Record<Mode, string> = {
  browse: '讀取既有標籤與封面，使用 Windows 縮圖。不新增或修改 .ctp。',
  tags: '手動儲存標籤、備註或封面時才寫入 .ctp。不自動套用規則，也不建立縮圖快取。',
  full: '可儲存標籤、備註與封面，依資料夾規則自動貼標，並在 .ctp 建立縮圖快取。',
};
const dialog = ref<HTMLDialogElement>();
const editing = ref<string | null>(null);
const path = computed(() => editing.value ?? props.selectedPath);
const current = computed(() => path.value && props.selectedPath && pathKey(path.value) === pathKey(props.selectedPath));
const mode = ref<Mode>('browse');
const effective = ref<EffectiveMode>();
const lookupError = ref('');
const settings = ref<FolderSetting[]>([]);
const listError = ref('');
const loading = ref(true);
const busy = ref(false);
const removing = ref('');
const notice = ref('');
const failed = ref(false);
const listenError = ref(false);
const canSave = computed(() => !busy.value && !!effective.value &&
  (!effective.value.explicit || mode.value !== effective.value.mode));
const source = computed(() => {
  if (!effective.value) return '';
  if (effective.value.explicit) return '此資料夾已個別設定';
  return effective.value.source ? '繼承自 ' + effective.value.source : '使用預設模式';
});
const indicator = computed(() => {
  if (!props.selectedPath) return '設定清單';
  if (lookupError.value) return '查詢失敗';
  return effective.value ? modeNames[effective.value.mode] : '查詢中…';
});

let lookupId = 0;
let listId = 0;
let stop: (() => void) | undefined;
let disposed = false;
async function lookup(keepChoice = false) {
  const id = ++lookupId;
  const target = path.value;
  const previous = effective.value;
  const dirty = keepChoice && previous && previous.mode !== mode.value;
  lookupError.value = '';
  if (!keepChoice) effective.value = undefined;
  if (!target) return;
  try {
    const result = await folderMode(target);
    if (id !== lookupId) return;
    effective.value = result;
    if (!dirty || previous?.mode !== result.mode || previous?.source !== result.source) mode.value = result.mode;
  } catch (error) {
    if (id !== lookupId) return;
    effective.value = undefined;
    lookupError.value = '無法查詢此資料夾：' + String(error);
  }
}
watch(path, () => {
  notice.value = '';
  removing.value = '';
  mode.value = 'browse';
  void lookup();
}, { flush: 'sync' });

async function refresh() {
  const id = ++listId;
  try {
    const next = await listFolderModes();
    if (id !== listId) return;
    settings.value = next;
    listError.value = '';
  } catch (error) {
    if (id === listId) listError.value = '無法讀取設定清單：' + String(error);
  } finally {
    if (id === listId) loading.value = false;
  }
}
function open(target?: string) {
  editing.value = target ?? null;
  notice.value = '';
  removing.value = '';
  if (effective.value) mode.value = effective.value.mode;
  if (lookupError.value || listenError.value) void lookup();
  void refresh();
  dialog.value?.showModal();
}
defineExpose({ open });
async function edit(target: string | null) {
  editing.value = target;
  removing.value = '';
  notice.value = '';
  await nextTick();
  if (dialog.value) dialog.value.scrollTop = 0;
  dialog.value?.querySelector<HTMLElement>('.location')?.focus();
}
async function save(target: string, value: Mode | null) {
  if (busy.value || !target || (value !== null && (!canSave.value || target !== path.value))) return;
  busy.value = true;
  notice.value = '';
  try {
    const updated = await setFolderMode(target, value);
    if (disposed) return;
    ++listId;
    settings.value = updated;
    loading.value = false;
    listError.value = '';
    failed.value = false;
    removing.value = '';
    notice.value = value === null ? '已移除個別設定，既有資料會保留。' : '已設定為「' + modeNames[value] + '」。';
    await lookup();
  } catch (error) {
    failed.value = true;
    notice.value = '無法儲存資料夾設定：' + String(error);
  } finally {
    busy.value = false;
  }
}
async function askRemove(target: string) {
  removing.value = target;
  notice.value = '';
  await nextTick();
  dialog.value?.querySelector<HTMLButtonElement>('.confirm button')?.focus();
}
function close() {
  if (!busy.value) dialog.value?.close();
}
onMounted(async () => {
  void lookup();
  try {
    stop = await onChange(paths => {
      if (!paths.length && !busy.value) {
        if (dialog.value?.open) void refresh();
        void lookup(true);
      }
    });
    if (disposed) stop();
  } catch {
    listenError.value = true;
  }
});
onBeforeUnmount(() => {
  disposed = true;
  ++lookupId;
  ++listId;
  stop?.();
});
</script>

<template>
  <div class="management">
    <button class="entry" type="button" aria-haspopup="dialog"
      :title="selectedPath ? [selectedPath, indicator, source].filter(Boolean).join(' · ') : '查看已個別設定的資料夾'"
      @click="open()">
      <span><AppIcon name="shield" :size="16" />資料夾管理</span>
      <strong :class="{ enabled: selectedPath && effective && effective.mode !== 'browse' }">
        {{ indicator }}<AppIcon name="chevron-right" :size="13" />
      </strong>
    </button>
    <dialog ref="dialog" role="dialog" aria-label="資料夾管理" @keydown.stop @click.self="close"
      @cancel="busy && $event.preventDefault()" @close="editing = null">
      <div class="sheet">
        <header>
          <h2>資料夾管理</h2>
          <button type="button" title="重新整理" aria-label="重新整理" :disabled="busy" @click="refresh(); lookup(true)">
            <AppIcon name="refresh" :size="16" />
          </button>
          <button type="button" title="關閉" aria-label="關閉" :disabled="busy" @click="close"><AppIcon name="x" :size="18" /></button>
        </header>
        <p v-if="listenError" role="status">無法接收其他視窗的變更，請按重新整理。</p>
        <form v-if="path" @submit.prevent="save(path!, mode)">
          <div class="row">
            <strong tabindex="-1" class="location">{{ path }}</strong>
            <button v-if="!current && selectedPath" type="button" :disabled="busy" @click="edit(null)">回到目前資料夾</button>
          </div>
          <p v-if="lookupError" role="alert">{{ lookupError }}</p>
          <p v-else-if="effective" class="status">目前為<strong>{{ modeNames[effective.mode] }}</strong> · {{ source }}</p>
          <p v-else>正在查詢此資料夾…</p>
          <fieldset :disabled="busy || !effective || !!removing">
            <legend>管理模式</legend>
            <label v-for="(name, key) in modeNames" :key="key" :class="{ chosen: mode === key }">
              <input v-model="mode" type="radio" name="management-mode" :value="key" @change="notice = ''" />
              <span><strong>{{ name }}</strong><small>{{ descriptions[key] }}</small></span>
            </label>
          </fieldset>
          <div class="row">
            <button class="primary" type="submit" :disabled="!canSave || !!removing">
              {{ effective?.explicit ? '儲存變更' : '套用至此資料夾' }}
            </button>
            <button v-if="effective?.explicit" type="button" :disabled="busy" @click="askRemove(path!)">改回繼承</button>
          </div>
        </form>
        <p v-else>選取目錄中的資料夾，就能在這裡設定管理模式。</p>
        <div v-if="removing" class="confirm" role="alert">
          <p>移除「{{ removing }}」的個別設定？將改用上層設定，若無則回到純瀏覽。既有資料會保留。</p>
          <div class="row">
            <button type="button" :disabled="busy" @click="save(removing, null)">確認移除</button>
            <button type="button" :disabled="busy" @click="removing = ''">取消</button>
          </div>
        </div>
        <p v-if="notice" :role="failed ? 'alert' : 'status'">{{ notice }}</p>
        <details :open="!path">
          <summary>已個別設定的資料夾<span v-if="!loading && !listError">（{{ settings.length }}）</span></summary>
          <p v-if="listError" role="alert">{{ listError }}</p>
          <p v-else-if="loading" role="status">正在載入設定…</p>
          <p v-else-if="!settings.length">尚未設定，所有資料夾都使用純瀏覽。</p>
          <ul v-else>
            <li v-for="entry in settings" :key="entry.path" class="row">
              <span class="location">{{ entry.path }}</span>
              <strong>{{ modeNames[entry.mode] }}</strong>
              <button type="button" :disabled="busy" :aria-label="'變更 ' + entry.path + ' 的模式'" @click="edit(entry.path)">變更</button>
              <button type="button" :disabled="busy" :aria-label="'移除 ' + entry.path + ' 的設定，改回繼承'"
                @click="askRemove(entry.path)">移除設定</button>
            </li>
          </ul>
        </details>
      </div>
    </dialog>
  </div>
</template>

<style scoped>
.management { flex: none; min-width: 0; padding: 4px 7px; border-top: 1px solid var(--line-default); color: var(--content-primary); }
button, summary { cursor: pointer; }
button { font: inherit; color: inherit; border: 1px solid var(--line-default); background: var(--surface-panel); padding: 6px 11px; border-radius: var(--radius-sm); }
.entry, header, .row { display: flex; align-items: center; flex-wrap: wrap; gap: 7px; }
.entry, header button { border: none; background: transparent; }
.entry { width: 100%; padding: 8px 7px; font-size: max(12px, 0.8125rem); gap: 4px 6px; line-height: 1.4; text-align: left; }
.entry span, .entry strong { display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; }
.entry strong { margin-left: auto; font-size: max(12px, 0.75rem); color: var(--content-secondary); font-weight: 500; }
.entry .enabled, .status strong, li.row > strong { color: var(--accent); }
.entry :deep(svg) { flex: none; }
dialog { margin: auto; padding: 0; width: min(40rem, 94vw); max-height: 90vh; overflow: auto; overscroll-behavior: contain;
  color: var(--content-primary); background: var(--surface-raised); border: 1px solid var(--line-default); border-radius: var(--radius-lg);
  box-shadow: var(--shadow-modal); font-size: max(12px, 0.85rem); line-height: 1.5; }
dialog::backdrop { background: var(--bg-scrim); }
.sheet, form, .confirm, fieldset { display: grid; gap: 10px; min-width: 0; }
.sheet { padding: 0 18px 16px; }
header { position: sticky; top: 0; z-index: 1; padding: 12px 0 8px; border-bottom: 1px solid var(--line-default); background: var(--surface-raised); }
header button { display: grid; place-items: center; padding: 7px; }
h2 { font-size: 1.16em; margin-right: auto; }
.location { min-width: 0; flex: 1 1 190px; overflow-wrap: anywhere; user-select: text; }
p, small { color: var(--content-secondary); overflow-wrap: anywhere; }
p[role="alert"] { color: var(--color-danger); }
.status > strong:first-child { margin-inline-start: 4px; }
fieldset { border: none; gap: 4px; }
legend, summary { font-weight: 600; }
legend { margin-bottom: 4px; }
label { display: flex; align-items: flex-start; gap: 9px; padding: 8px 10px; border: 1px solid transparent; border-radius: var(--radius-sm); }
label:focus-within { outline: 2px solid var(--accent); outline-offset: 1px; }
label input { margin-top: 0.3em; accent-color: var(--accent); }
fieldset:enabled label { cursor: pointer; }
fieldset:enabled label:hover { background: var(--surface-hover); }
label.chosen { background: var(--accent-bg-subtle); border-color: var(--accent-border); }
small { display: block; font-size: max(12px, 0.92em); }
details { min-width: 0; border-top: 1px solid var(--line-default); }
summary { padding: 10px 0 4px; }
li { padding: 8px 0; }
li + li { border-top: 1px solid var(--line-default); }
.confirm { padding: 10px; background: var(--accent-bg-subtle); border-radius: var(--radius-sm); }
button:disabled { opacity: 0.55; cursor: default; }
button:focus-visible, summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
button.primary { background: var(--accent); color: var(--text-on-accent); border-color: var(--accent); }
button:hover:not(:disabled) { background: var(--surface-hover); }
button.primary:hover:not(:disabled) { background: var(--accent-hover); }
</style>
