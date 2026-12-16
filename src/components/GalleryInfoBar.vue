<script setup lang="ts">
import { computed } from 'vue';
import type { Tag } from '../api';
import { groupKeys, tagGroups, type GalleryFilter, type TagGroup } from '../utils/galleryFilters';
import AppIcon from './AppIcon.vue';

const props = defineProps<{
  loading: boolean;
  count: number;
  totalCount: number;
  paged: boolean;
  current: GalleryFilter;
  tags: Tag[];
  sizeLabel: string;
}>();
const emit = defineEmits<{
  (e: 'clear'): void;
  (e: 'remove', group: TagGroup, id: number): void;
}>();
const names = computed(() => new Map(props.tags.map(tag => [tag.id, tag.name])));
const active = computed(() => groupKeys.flatMap(group =>
  props.current.tags[group].map(id => ({ group, id, label: tagGroups[group] + ' · ' + (names.value.get(id) ?? id) }))
));
</script>

<template>
  <div class="info-bar" aria-label="內容摘要">
    <span v-if="loading" class="summary" role="status">讀取中…</span>
    <span v-else class="summary" aria-live="polite">
      <span v-if="paged">共 {{ totalCount }} 項 · 本頁 {{ count }} 項</span>
      <span v-else>顯示 {{ count }}<template v-if="count !== totalCount"> / {{ totalCount }}</template> 項</span>
      <span v-if="sizeLabel"> · {{ sizeLabel }}</span>
      <span v-if="current.frequent"> · 依開啟次數排序</span>
    </span>
    <button v-if="(count || !current.search) && (current.search || current.frequent || active.length)" class="clear" @click="emit('clear')">清除篩選</button>
    <slot />
    <div v-if="active.length" class="conditions">
      <button v-for="tag in active" :key="tag.id" class="filter" :class="{ exclude: tag.group === 'exclude' }"
        :title="tag.label" :aria-label="'移除條件 ' + tag.label" @click="emit('remove', tag.group, tag.id)">
        <span>{{ tag.label }}</span><AppIcon name="x" :size="13" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.info-bar, .conditions { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; min-width: 0; }
.info-bar { min-height: 25px; margin: 9px 2px 0; font-size: max(12px, 0.78rem); color: var(--content-secondary); }
.summary { font-variant-numeric: tabular-nums; }
.conditions { width: 100%; max-height: 64px; overflow-y: auto; padding: 2px; }
button {
  font: inherit;
  color: var(--accent);
  background: transparent;
  border: none;
  border-radius: var(--radius-sm);
  cursor: pointer;
  padding: 3px 7px;
}
.filter { display: inline-flex; align-items: center; gap: 6px; background: var(--accent-bg-subtle); max-width: 100%; }
.filter span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.filter.exclude { color: var(--color-danger); background: var(--color-danger-bg-subtle); }
button:hover { text-decoration: underline; }
</style>
