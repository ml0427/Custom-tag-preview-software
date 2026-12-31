<script setup lang="ts">
import type { Tag } from '../api';
import type { TagGroup } from '../utils/galleryFilters';
import { tagGroups } from '../utils/galleryFilters';

defineProps<{ tag: Tag; selected: boolean; count?: number; group?: TagGroup; pinned?: boolean }>();
</script>

<template>
  <button class="tag-line" type="button" draggable="true" :aria-pressed="selected"
    :title="tag.name + ' · 雙擊搜尋，中鍵另開分頁，右鍵更多選項'">
    <svg viewBox="0 0 20 20" width="15" height="15" fill="none" stroke="currentColor" aria-hidden="true">
      <path d="M2.5 3h7l8 8-6.5 6.5-8.5-8z" stroke-linejoin="round" />
      <circle cx="6.5" cy="6.5" r="1.15" />
    </svg>
    <span>{{ tag.name }}</span>
    <small v-if="pinned" title="已釘選">★</small>
    <small v-if="group" :title="tagGroups[group]">{{ group === 'exclude' ? '−' : group === 'all' ? '全' : '任' }}</small>
    <small>{{ count ?? 0 }}</small>
  </button>
</template>

<style scoped>
.tag-line {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  min-width: 0;
  min-height: 30px;
  padding: 4px 8px;
  color: var(--content-primary);
  text-align: start;
  background: transparent;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  font: inherit;
  cursor: default;
  user-select: none;
}
.tag-line:hover { background: var(--surface-hover); }
.tag-line[aria-pressed="true"] { background: var(--accent-bg-subtle); border-color: var(--accent-border); }
.tag-line:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
svg { flex: none; color: var(--accent); }
span { flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
small { color: var(--content-secondary); font-size: 12px; font-variant-numeric: tabular-nums; }
</style>
