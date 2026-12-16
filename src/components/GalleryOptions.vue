<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from 'vue';
import type { Tag } from '../api';
import { DENSITIES, type Density } from '../composables/useGalleryViewState';
import { useToast } from '../composables/useToast';
import { filterIds, readSavedFilters, type GalleryFilter, type SavedFilter } from '../utils/galleryFilters';
import AppIcon from './AppIcon.vue';

const props = defineProps<{
  scope: string;
  grid: boolean;
  current: GalleryFilter;
  tags: Tag[];
}>();
const density = defineModel<Density>('density', { required: true });
const coverSize = defineModel<number>('coverSize', { required: true });
const emit = defineEmits<{ (e: 'apply', filter: GalleryFilter): void }>();
const { show, confirm } = useToast();
const root = ref<HTMLElement | null>(null);
const nameInput = ref<HTMLInputElement | null>(null);
const open = ref<'view' | 'filters' | null>(null);
const name = ref('');
const key = 'gallery:' + props.scope + ':saved-filters';
const saved = ref(readSavedFilters(localStorage.getItem(key)));
const known = computed(() => new Set(props.tags.map(tag => tag.id)));
const canSave = computed(() => !!(props.current.search || props.current.frequent || filterIds(props.current.tags).length));
const unavailable = (filter: SavedFilter) => filterIds(filter.tags).some(id => !known.value.has(id));

function toggle(panel: 'view' | 'filters') {
  open.value = open.value === panel ? null : panel;
  if (open.value === 'filters' && canSave.value) nextTick(() => nameInput.value?.focus());
}
function closeOutside(event: Event) {
  if (open.value && !root.value?.contains(event.target as Node)) open.value = null;
}
onMounted(() => document.addEventListener('pointerdown', closeOutside));
onUnmounted(() => document.removeEventListener('pointerdown', closeOutside));

function store(next: SavedFilter[]) {
  try {
    localStorage.setItem(key, JSON.stringify(next));
    saved.value = next;
    return true;
  } catch {
    show('無法儲存篩選，請確認本機儲存空間。', 'error');
    return false;
  }
}
async function save() {
  const label = name.value.trim();
  if (!label || !canSave.value) return;
  const entry = { ...props.current, name: label };
  if (saved.value.some(item => item.name === label) && !await confirm('更新已儲存的「' + label + '」？')) return;
  if (store([entry, ...saved.value.filter(item => item.name !== label)])) {
    show('已儲存「' + label + '」', 'success');
    name.value = '';
    open.value = null;
  }
}
async function remove(item: SavedFilter) {
  if (await confirm('刪除已儲存的篩選「' + item.name + '」？')) {
    store(saved.value.filter(value => value.name !== item.name));
  }
}
</script>

<template>
  <div class="gallery-options" ref="root" @keydown.esc="open = null">
    <button type="button" class="option-trigger" :aria-expanded="open === 'filters'" title="儲存與套用篩選" aria-label="儲存與套用篩選" @click="toggle('filters')">
      <AppIcon name="bookmark" :size="16" /><span>儲存篩選</span>
    </button>
    <button v-if="grid" type="button" class="option-trigger" :aria-expanded="open === 'view'" title="封面設定" aria-label="封面設定" @click="toggle('view')">
      <AppIcon name="adjust" :size="16" /><span>封面設定</span>
    </button>
    <div v-if="open === 'view' && grid" class="options-menu surface-popover">
      <label class="size-control">
        <span>封面大小</span>
        <input type="range" v-model.number="coverSize" min="100" max="300" step="10" aria-label="封面大小" />
      </label>
      <div class="density-options" role="group" aria-label="資訊密度">
        <button v-for="(label, mode) in DENSITIES" :key="mode" :aria-pressed="density === mode" @click="density = mode">{{ label }}</button>
      </div>
      <p>{{ density === 'cover' ? '只顯示封面' : density === 'standard' ? '顯示檔名與標籤' : '另顯示容量、頁數與開啟次數' }}</p>
      <button class="link" @click="density = 'standard'; coverSize = 150">還原預設</button>
    </div>
    <div v-if="open === 'filters'" class="options-menu surface-popover">
      <strong>已存篩選</strong>
      <p>{{ scope === 'tags' ? '跨目錄套用標籤、搜尋與常用條件' : '將搜尋與常用條件套用到目前目錄' }}</p>
      <form v-if="canSave" @submit.prevent="save">
        <input ref="nameInput" v-model="name" maxlength="64" aria-label="篩選名稱" placeholder="為目前條件命名" />
        <button type="submit" class="save" :disabled="!name.trim()">儲存</button>
      </form>
      <p v-else-if="!saved.length">先設定篩選條件，再回來儲存。</p>
      <div v-for="item in saved" :key="item.name" class="saved-row">
        <button class="load" :title="item.name" :disabled="unavailable(item)" @click="emit('apply', item); open = null">
          {{ item.name }}{{ unavailable(item) ? '（標籤已移除）' : '' }}
        </button>
        <button type="button" :aria-label="'刪除篩選 ' + item.name" title="刪除篩選" @click="remove(item)">
          <AppIcon name="trash" :size="15" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.gallery-options { position: relative; display: flex; gap: 4px; flex: none; }
button, input {
  font: inherit;
  font-size: max(13px, 0.82rem);
  color: var(--content-secondary);
  border: 1px solid transparent;
  background: transparent;
  border-radius: var(--radius-sm);
  padding: 6px 8px;
  min-height: 32px;
}
button { display: flex; align-items: center; gap: 6px; cursor: pointer; white-space: nowrap; }
button:disabled { opacity: 0.6; cursor: default; }
.density-options button { flex: 1; justify-content: center; padding-inline: 4px; border-color: var(--line-default); }
button:hover:not(:disabled), button[aria-expanded="true"] {
  background: var(--surface-hover);
  color: var(--content-primary);
}
button[aria-pressed="true"], .save { background: var(--accent); color: var(--text-on-accent); }
.options-menu {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  width: min(304px, calc(100cqw - 4px));
  max-height: min(420px, calc(100vh - 120px));
  overflow-y: auto;
  z-index: 220;
  padding: 14px;
  background: var(--surface-raised);
  color: var(--content-primary);
  display: grid;
  gap: 9px;
  font-size: 14px;
}
p { margin: 0; font-size: 12px; color: var(--content-secondary); }
.size-control, form, .saved-row, .density-options { display: flex; align-items: center; gap: 5px; min-width: 0; }
.density-options { flex-wrap: wrap; }
input { min-width: 0; flex: 1; accent-color: var(--accent); }
form input { background: var(--surface-input); border-color: var(--line-default); }
.link { color: var(--accent); justify-self: start; }
.load { min-width: 0; flex: 1; white-space: normal; overflow-wrap: anywhere; text-align: left; }
@container gallery (max-width: 560px) {
  .option-trigger span { display: none; }
  .option-trigger { padding-inline: 7px; }
}
</style>
