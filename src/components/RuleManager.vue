<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import type { ItemType } from '../api';
import { useCategoryManage } from '../composables/useCategoryManage';
import { useToast } from '../composables/useToast';
import AppIcon from './AppIcon.vue';
import CategoryEditor from './CategoryEditor.vue';

const props = defineProps<{ initialRuleName?: string }>();
const emit = defineEmits<{ (e: 'close'): void; (e: 'categorySaved'): void }>();
const {
  itemTypes, load, selected, isNew, saving, form, extInput,
  selectType, selectFirst, startNew, addRule, removeRule, addExt, removeExt, save, deleteType,
} = useCategoryManage();
const { show, confirm, confirmState, resolveConfirm } = useToast();
const dialog = ref<HTMLElement>();
const editor = ref<HTMLElement>();
const ready = ref(false);
const error = ref('');
const snapshot = ref('');
const dirty = computed(() => ready.value && (!!extInput.value.trim() || JSON.stringify(form.value) !== snapshot.value));
let previousFocus: HTMLElement | null = null;

function remember() {
  snapshot.value = JSON.stringify(form.value);
  void nextTick(() => {
    dialog.value?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  });
}
function select(type?: ItemType) {
  if (type) selectType(type);
  else startNew();
  remember();
  if (editor.value) editor.value.scrollTop = 0;
}
async function initialize() {
  error.value = '';
  try {
    await load(true);
    const requested = itemTypes.value.find(type => type.name === props.initialRuleName);
    if (props.initialRuleName && !requested) show('找不到指定的規則集。', 'error');
    const initial = requested ?? itemTypes.value.find(type => type.name === 'comic');
    if (initial) selectType(initial);
    else selectFirst();
    ready.value = true;
    remember();
  } catch (e) {
    error.value = '無法讀取標籤規則：' + String(e);
  }
}
async function mayLeave() {
  if (saving.value || confirmState.visible) return false;
  return !dirty.value || confirm('目前的規則集有尚未儲存的變更，要放棄這些變更嗎？', {
    confirmLabel: '放棄變更', cancelLabel: '繼續編輯',
  });
}
async function changeRule(type?: ItemType) {
  if (selected.value?.id === type?.id || !await mayLeave()) return;
  select(type);
}
watch(() => props.initialRuleName, name => {
  if (!ready.value || !name) return;
  const rule = itemTypes.value.find(type => type.name === name);
  if (rule) void changeRule(rule);
  else show('找不到指定的規則集。', 'error');
});
async function close() {
  if (await mayLeave()) emit('close');
}
async function saveRuleSet() {
  if (!ready.value || saving.value || confirmState.visible) return;
  if (extInput.value.trim()) addExt();
  if (await save()) {
    remember();
    emit('categorySaved');
  }
}
async function deleteRuleSet() {
  if (!selected.value || !await mayLeave()) return;
  if (await deleteType(selected.value)) {
    remember();
    if (editor.value) editor.value.scrollTop = 0;
    emit('categorySaved');
  }
}

function onKey(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === 'Escape') {
    event.preventDefault();
    event.stopPropagation();
    if (confirmState.visible) resolveConfirm(confirmState.skipLabel ? null : false);
    else void close();
    return;
  }
  if (confirmState.visible) return;
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 's') {
    event.preventDefault();
    void saveRuleSet();
  }
  if (event.key !== 'Tab' || !dialog.value) return;
  const nodes = Array.from(dialog.value.querySelectorAll<HTMLElement>(
    'button:enabled, input:enabled, textarea:enabled, select:enabled, summary',
  )).filter(el => el.getClientRects().length);
  const first = nodes[0];
  const last = nodes[nodes.length - 1];
  if (!first || !last) return;
  const active = document.activeElement;
  if (active === dialog.value || !dialog.value.contains(active) || active === (event.shiftKey ? first : last)) {
    event.preventDefault();
    (event.shiftKey ? last : first).focus();
  }
}
onMounted(() => {
  previousFocus = document.activeElement as HTMLElement | null;
  dialog.value?.focus();
  window.addEventListener('keydown', onKey, true);
  void initialize();
});
onUnmounted(() => {
  window.removeEventListener('keydown', onKey, true);
  previousFocus?.focus();
});
</script>

<template>
  <Teleport to="body">
    <div class="rule-overlay" @click.self="close">
      <section ref="dialog" class="rule-manager" role="dialog" aria-modal="true" aria-label="標籤規則" tabindex="-1">
        <header>
          <AppIcon name="adjust" />
          <h1>標籤規則</h1>
          <span role="status">{{ saving ? '處理中…' : dirty ? '尚未儲存' : '' }}</span>
          <button class="close" type="button" aria-label="關閉標籤規則" title="關閉 (Esc)" :disabled="saving" @click="close">
            <AppIcon name="x" />
          </button>
        </header>
        <div v-if="error" role="alert" class="message">
          <p>{{ error }}</p>
          <button type="button" @click="initialize">重新載入</button>
        </div>
        <p v-else-if="!ready" role="status" class="message">載入標籤規則中…</p>
        <div v-else class="workspace">
          <nav aria-label="規則集">
            <button class="add" type="button" :aria-current="isNew ? 'true' : undefined"
              :disabled="saving" @click="changeRule()">＋ 新增規則集</button>
            <div class="rule-list">
              <span v-if="!itemTypes.length" class="empty">尚無規則集</span>
              <button v-for="type in itemTypes" :key="type.id" type="button" class="rule-link"
                :aria-current="selected?.id === type.id ? 'true' : undefined" :title="type.displayName"
                :disabled="saving" @click="changeRule(type)">
                <span :style="{ color: type.color || undefined }">{{ type.icon }}</span>
                <span class="name">{{ type.displayName }}</span>
                <small>{{ type.tagRules.length }}</small>
              </button>
            </div>
          </nav>
          <div ref="editor" class="editor" :inert="saving" :aria-busy="saving">
            <CategoryEditor :key="selected?.id ?? 'new'" :isNew="isNew" :saving="saving" :form="form"
              v-model:extInput="extInput" @addExt="addExt" @removeExt="removeExt"
              @addRule="addRule" @removeRule="removeRule" @save="saveRuleSet">
              <template #actions>
                <button v-if="selected" type="button" class="delete" :disabled="saving" @click="deleteRuleSet">
                  刪除規則集
                </button>
              </template>
            </CategoryEditor>
          </div>
        </div>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.rule-overlay {
  position: fixed;
  inset: 0;
  z-index: 1600;
  display: grid;
  place-items: center;
  background: var(--bg-overlay-strong);
}
.rule-manager {
  display: flex;
  flex-direction: column;
  width: min(1100px, 96vw);
  height: min(860px, 94vh);
  border: 1px solid var(--line-default);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-modal);
  background: var(--surface-canvas);
  color: var(--content-primary);
  font-size: max(12px, 0.86rem);
  overflow: hidden;
  outline: none;
}
header, .rule-link, .close { display: flex; align-items: center; gap: 8px; }
header { padding: 8px 12px; background: var(--surface-panel); border-bottom: 1px solid var(--line-default); }
h1 { font-size: 1rem; font-weight: 600; }
header span, .empty, small { color: var(--content-secondary); font-size: 0.9em; }
button { background: transparent; color: inherit; font: inherit; padding: 8px; border-radius: var(--radius-sm); }
button:disabled { opacity: 0.5; cursor: wait; }
button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
.close { margin-inline-start: auto; }
.message { padding: 16px; overflow-wrap: anywhere; overflow: auto; }
.workspace { display: grid; grid-template-columns: clamp(185px, 23%, 270px) minmax(0, 1fr); min-height: 0; flex: 1; }
nav { display: flex; flex-direction: column; gap: 8px; padding: 10px; min-height: 0; border-right: 1px solid var(--line-default); }
.rule-list { overflow: auto; }
.rule-link { width: 100%; text-align: start; }
.name { flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.add, .message button { color: var(--accent); border: 1px solid var(--line-default); }
button:hover:enabled { background: var(--surface-hover); }
nav button[aria-current="true"] { background: var(--accent-bg-subtle); color: var(--accent); font-weight: 600; }
.editor { min-height: 0; overflow: auto; padding: 0 clamp(10px, 2vw, 24px) 20px; overflow-wrap: anywhere; }
.editor :deep(.type-form) { padding: 0; overflow: visible; }
.editor :deep(.form-header) { flex-wrap: wrap; background: var(--surface-canvas); }
.editor :deep(.section-heading.with-action) { flex-wrap: wrap; }
.editor :deep(.form-title-block) { flex-basis: min(12rem, 100%); }
.delete { color: var(--color-danger); border: 1px solid var(--line-default); font-size: 0.8rem; padding: 7px 12px; }
.delete:hover:enabled { background: var(--color-danger-bg-subtle); }
@media (max-width: 760px) {
  .rule-manager { width: 100vw; height: 100vh; border-radius: 0; }
  .workspace { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  nav { flex-direction: row; align-items: center; padding: 6px; border: 0; border-bottom: 1px solid var(--line-default); }
  .add { flex: none; }
  .rule-list { display: flex; gap: 4px; }
  .rule-link { flex: none; width: auto; max-width: min(220px, 100%); }
}
@media (max-height: 540px), (max-width: 500px) {
  .editor :deep(.form-header) { position: static; }
}
</style>
