<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import type { Tag, Item } from '../api';
import { groupQuickTags, selectionTagCounts, useTagShortcuts } from '../composables/useTagShortcuts';
import AppIcon from './AppIcon.vue';

const props = defineProps<{
  tags: Tag[];
  items: Item[];
  total: number;
  busy: boolean;
}>();
const emit = defineEmits<{
  (e: 'change', tag: Tag | string, add: boolean): void;
  (e: 'close'): void;
}>();
const search = ref('');
const { pinned, recent, togglePin } = useTagShortcuts();
const counts = computed(() => selectionTagCounts(props.items));
const result = computed(() => groupQuickTags(
  props.tags, counts.value, props.total, pinned.value, recent.value, search.value,
));
const count = (tag: Tag) => counts.value.get(tag.id) ?? 0;
const canAdd = (tag: Tag) => count(tag) < props.total;
const addLabel = (tag: Tag) => count(tag) ? '補齊' : '加入';

function submit() {
  const term = search.value.trim();
  if (!term || props.busy) return;
  const tag = result.value.exact;
  if (!tag || canAdd(tag)) emit('change', tag ?? term, true);
}
watch(() => props.busy, busy => {
  if (!busy && result.value.exact && !canAdd(result.value.exact)) search.value = '';
});
</script>

<template>
  <aside class="quick-pane" aria-label="快速貼標" @keydown.esc="emit('close')">
    <header>
      <div>
        <h2>快速貼標</h2>
        <p :title="total === 1 ? items[0]?.name : ''">{{ total === 1 && items[0] ? items[0].name : '已選取 ' + total + ' 項' }}</p>
      </div>
      <button type="button" aria-label="關閉快速貼標" @click="emit('close')"><AppIcon name="x" :size="16" /></button>
    </header>
    <div class="quick-search">
      <AppIcon name="search" :size="16" />
      <input v-model="search" placeholder="搜尋或建立標籤" aria-label="搜尋或建立標籤" :disabled="busy"
        @keydown.enter.prevent="!$event.isComposing && submit()" />
      <button v-if="search" aria-label="清除標籤搜尋" @click="search = ''"><AppIcon name="x" :size="14" /></button>
    </div>
    <p v-if="total > items.length" class="note">加入標籤時，會一併匯入 {{ total - items.length }} 個尚未追蹤的項目。</p>
    <p v-if="busy" class="note" role="status">正在更新標籤…</p>
    <div class="quick-list">
      <button v-if="search.trim() && !result.exact" class="create" :disabled="busy" @click="submit">
        ＋ 建立並加入「{{ search.trim() }}」
      </button>
      <p v-if="!tags.length && !search" class="note">輸入名稱即可建立第一個標籤。</p>
      <section v-for="group in result.groups" :key="group.label">
        <h3>{{ group.label }}</h3>
        <div v-for="tag in group.tags" :key="tag.id" class="quick-tag">
          <button class="pin" :aria-pressed="pinned.includes(tag.id)"
            :aria-label="(pinned.includes(tag.id) ? '取消釘選 ' : '釘選 ') + tag.name"
            :title="pinned.includes(tag.id) ? '取消釘選' : '釘選'" @click="togglePin(tag.id)">
            <AppIcon name="pin" :size="14" />
          </button>
          <span class="name" :title="tag.name">{{ tag.name }}</span>
          <span v-if="total > 1 && count(tag)" class="count">{{ count(tag) }}/{{ total }}</span>
          <button v-if="canAdd(tag)" class="add" :disabled="busy" :aria-label="addLabel(tag) + ' ' + tag.name"
            @click="emit('change', tag, true)">{{ addLabel(tag) }}</button>
          <button v-if="count(tag)" class="remove" :disabled="busy" :aria-label="'移除 ' + tag.name"
            title="從選取項目移除標籤" @click="emit('change', tag, false)">移除</button>
        </div>
      </section>
    </div>
  </aside>
</template>

<style scoped>
.quick-pane {
  display: flex;
  flex-direction: column;
  height: 100%;
  color: var(--content-primary);
  background: var(--surface-panel);
  border-left: 1px solid var(--line-default);
  font-size: max(13px, 0.84rem);
}
header, .quick-search, .quick-tag { display: flex; align-items: center; gap: 6px; }
header { justify-content: space-between; padding: 15px 12px 10px 16px; }
header div { min-width: 0; }
h2 { font-size: 1rem; font-weight: 600; }
header p, .name { text-overflow: ellipsis; white-space: nowrap; overflow: hidden; }
header p, .count, .note, h3 { font-size: max(12px, 0.76rem); color: var(--content-secondary); }
.note { padding: 8px 15px; }
.quick-search {
  flex: none;
  margin: 0 12px 6px;
  background: var(--surface-input);
  border: 1px solid var(--line-default);
  border-radius: var(--radius-md);
  padding: 0 6px 0 9px;
  color: var(--content-secondary);
  height: 38px;
}
.quick-search:focus-within { border-color: var(--accent); box-shadow: var(--ring-focus); }
input, button { font: inherit; background: transparent; color: inherit; padding: 0; border: none; }
input { flex: 1; min-width: 0; outline: none; }
button { padding: 5px; display: inline-flex; justify-content: center; align-items: center; min-height: 30px; flex: none; border-radius: var(--radius-sm); }
button:hover { background: var(--surface-hover); }
button:disabled { opacity: 0.55; }
.quick-list { flex: 1; min-height: 0; overflow-y: auto; padding: 0 12px 16px; }
.quick-tag { border-bottom: 1px solid var(--line-subtle); padding: 4px 0; gap: 3px; flex-wrap: wrap; }
h3 { margin: 14px 0 5px; font-weight: 600; }
.name { flex: 1; min-width: 45px; }
.count { font-variant-numeric: tabular-nums; }
.pin { color: var(--content-muted); width: 26px; }
.create { width: 100%; overflow-wrap: anywhere; margin-top: 6px; text-align: left; }
.pin[aria-pressed="true"], .add, .create { background: var(--accent-bg-subtle); color: var(--accent); }
.add:hover, .create:hover { background: var(--accent); color: var(--text-on-accent); }
.remove { color: var(--content-secondary); }
.remove:hover { color: var(--color-danger); background: var(--color-danger-bg-subtle); }
</style>
