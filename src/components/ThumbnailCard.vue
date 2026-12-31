<script setup lang="ts">
import { useTagVisibility } from '../composables/useTagVisibility'
const showTags = useTagVisibility()
import { showExtensions } from '../composables/useExplorer'
import { displayName, type View } from '../utils/explorer'
import { computed, ref, nextTick } from 'vue';
import { type Item, type FileItem, type Tag } from '../api';
import type { Density } from '../composables/useGalleryViewState';
import { formatSize } from '../utils/format';

const props = defineProps<{
  item: FileItem;
  layout?: View['layout'];
  dbItem?: Item;
  isSelected: boolean;
  density: Density;
  coverUrl: string | null;
  showCover: boolean;
  icon: string;
  typeLabel: string;
  typeColor: string | null;
  searchQuery?: string;
  pageCount?: number | null;
  showOpenCount?: boolean;
  openCount?: number;
}>();

const emit = defineEmits<{
  (e: 'click', event: MouseEvent): void;
  (e: 'dblclick'): void;
  (e: 'tagClick', tag: Tag): void;
  (e: 'contextmenu', event: MouseEvent): void;
  (e: 'rename', newName: string): void;
  (e: 'imgError'): void;
}>();

const nameInput = ref<HTMLInputElement>();
const editing = ref(false);
const editName = ref(props.item.name);

const startRename = () => {
  editing.value = true;
  editName.value = props.item.name;
  nextTick(() => {
    nameInput.value?.select();
  });
};

defineExpose({ startRename });

const commitRename = () => {
  const n = editName.value.trim();
  if (n && n !== props.item.name) emit('rename', n);
  editing.value = false;
};

const highlightText = (text: string): string => {
  text = text.replaceAll('&','&amp;').replaceAll('<','&lt;').replaceAll('>','&gt;');
  const q = props.searchQuery?.trim();
  if (!q) return text;
  const escaped = q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return text.replace(new RegExp(`(${escaped})`, 'gi'), '<mark>$1</mark>');
};

const compact = computed(() => props.layout === 'small' || props.layout === 'list');
const descriptive = computed(() => props.layout === 'tiles' || props.layout === 'content');
const horizontal = computed(() => compact.value || descriptive.value);
const organize = computed(() => !horizontal.value && props.density === 'organize');
const immersive = computed(() => !horizontal.value && props.density === 'cover');
const tags = computed(() => showTags.value ? props.dbItem?.tags ?? [] : []);
</script>

<template>
  <div
    class="thumb-card archive-card"
    :class="{ selected: isSelected, immersive, horizontal, descriptive, organize, 'with-tags': showTags && !horizontal && !immersive }"
    :data-layout="layout || 'large'"
    :title="item.path"
    role="option"
    :aria-selected="isSelected"
    :aria-label="item.name"
    @click="emit('click', $event)"
    @dblclick="emit('dblclick')"
    @contextmenu.prevent.stop="emit('contextmenu', $event)"
  >
    <div class="thumb-cover">
      <img
        v-if="showCover && coverUrl"
        :src="coverUrl"
        :alt="item.name"
        class="thumb-img" draggable="false"
        @error="emit('imgError')"
      />
      <div v-else class="thumb-icon-placeholder">
        <span class="thumb-icon">{{ icon }}</span>
      </div>
      <div v-if="typeColor && density !== 'cover'" class="thumb-color-bar" :style="{ background: typeColor }"></div>
    </div>

    <div v-if="!immersive || editing" class="thumb-info">
      <div v-if="editing" class="thumb-rename-wrap">
        <input
          ref="nameInput" v-model="editName"
          :class="`grid-rename-input rename-input-${item.path.replace(/[^a-zA-Z0-9]/g, '')}`"
          @keyup.enter="commitRename"
          @keyup.escape="editing = false"
          @blur="editing = false"
          @click.stop
        />
      </div>
      <div v-else class="thumb-name" :title="item.name" v-html="highlightText(displayName(item.name,item.isDir,showExtensions))"></div>

      <div v-if="layout === 'content'" class="file-path" :title="item.path">{{ item.path }}</div>
      <div v-if="organize || descriptive" class="thumb-meta">
        <span v-if="typeLabel" class="thumb-type">{{ typeLabel }}</span>
        <span v-if="!item.isDir">{{ item.fileSize === 0 ? '0 B' : formatSize(item.fileSize ?? 0) }}</span>
        <span v-if="layout === 'content' && item.modifiedTime">{{ item.modifiedTime }}</span>
      </div>
      <div v-if="organize" class="thumb-meta">
        <span v-if="pageCount && pageCount > 0" class="thumb-badge">{{ pageCount }} 頁</span>
        <span class="thumb-open-count">使用 {{ openCount ?? 0 }} 次</span>
      </div>
      <div class="thumb-tags" v-if="!horizontal && tags.length > 0">
        <button
          v-for="tag in tags.slice(0, 2)"
          :key="tag.id"
          type="button"
          :title="tag.name"
          class="mini-tag"
          @click.stop="emit('tagClick', tag)"
          @dblclick.stop
        >{{ tag.name }}</button>
        <span v-if="tags.length > 2" class="tag-more">+{{ tags.length - 2 }}</span>
      </div>
    </div>
    <span v-if="!organize && showOpenCount && openCount" class="frequent-count">{{ openCount }} 次</span>
  </div>
</template>

<style scoped>
.thumb-card {
  display: flex;
  flex-direction: column;
  position: relative;
  align-items: center;
  min-width: 0;
  overflow: hidden;
  box-sizing: border-box;
  padding: 6px;
  background: transparent;
  color: var(--content-primary);
  border-radius: 4px;
  cursor: default;
  font-size: 0.875rem;
}

.thumb-card:hover { background: var(--surface-hover); }
.thumb-card.selected { background: var(--accent-bg-subtle); }
.thumb-card.selected.current {
  outline: 1px solid var(--accent-border);
  outline-offset: -1px;
}

.thumb-cover {
  position: relative;
  width: min(100%, var(--file-icon-size));
  height: var(--file-icon-size);
  aspect-ratio: 1;
  flex: none;
}
.thumb-img, .thumb-icon-placeholder {
  width: 100%;
  height: 100%;
  display: grid;
  place-items: center;
  object-fit: contain;
  background: transparent;
}
.thumb-icon { font-size: min(4rem, calc(var(--file-icon-size) * .88)); line-height: 1; }
.thumb-color-bar { position: absolute; bottom: 0; left: 10%; width: 80%; height: 2px; }
.thumb-info {
  width: 100%;
  min-width: 0;
  padding-top: 4px;
  text-align: center;
  box-sizing: border-box;
}
.with-tags .thumb-info {
  display: flex;
  flex: 1;
  flex-direction: column;
  text-align: left;
}
.thumb-name {
  overflow: hidden;
  font-size: clamp(12px, .8125rem, 16px);
  line-height: 18px;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  white-space: normal;
  overflow-wrap: anywhere;
}
.file-path, .thumb-meta, .frequent-count {
  font-size: 12px;
  line-height: 18px;
  font-variant-numeric: tabular-nums;
  color: var(--content-secondary);
}
.file-path, .thumb-meta span { text-overflow: ellipsis; overflow: hidden; white-space: nowrap; }
.thumb-meta { display: flex; gap: 8px; justify-content: center; }
.thumb-meta span:last-child { flex: none; }
.horizontal {
  flex-direction: row;
  gap: 8px;
  padding: 2px 6px;
}
.horizontal .thumb-info { flex: 1; padding-top: 0; text-align: left; }
.horizontal .thumb-meta, .with-tags .thumb-meta { justify-content: flex-start; }
.horizontal .thumb-name { display: block; white-space: nowrap; text-overflow: ellipsis; }
.horizontal .thumb-cover { width: var(--file-icon-size); }
.descriptive { gap: 12px; padding-inline: 10px; }
.descriptive .thumb-name { font-size: clamp(12px, .875rem, 17px); line-height: 20px; }
[data-layout="content"] { border-bottom: 1px solid var(--line-default); }
[data-layout="content"] .thumb-meta span:last-child { margin-left: auto; }
.frequent-count {
  position: absolute;
  left: 4px;
  top: 4px;
  padding-inline: 4px;
  border-radius: 3px;
  background: var(--surface-panel);
}
.horizontal .frequent-count { position: static; flex: none; }
.immersive .thumb-info {
  position: absolute;
  bottom: 0;
  width: 100%;
  padding: 4px;
  background: var(--surface-panel);
}
.thumb-tags {
  display: flex;
  flex: none;
  height: 22px;
  margin-top: auto;
  gap: 3px;
  align-items: center;
  overflow: hidden;
}

.mini-tag {
  font-family: var(--font-jp);
  font-size: 12px;
  padding: 1px 5px 2px;
  border-radius: var(--radius-sm);
  display: block;
  white-space: nowrap;
  min-width: 0;
  max-width: 100%;
  line-height: 18px;
  overflow: hidden;
  text-overflow: ellipsis;
  background: var(--accent-bg-subtle);
  border: 0;
  color: var(--accent);
  cursor: pointer;
  transition: background var(--transition-base);
}

.mini-tag:hover {
  background: var(--accent-bg-strong);
}

.mini-tag:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.tag-more { font-size: max(11px, 0.72rem); color: var(--text-tertiary); flex-shrink: 0; }

.thumb-rename-wrap { padding: 2px 0; }
.grid-rename-input {
  width: 100%;
  background: var(--bg-overlay-strong);
  border: 1px solid var(--accent);
  border-radius: 4px;
  color: var(--text-primary);
  font-size: 0.82rem;
  padding: 2px 6px;
  outline: none;
  box-sizing: border-box;
}

:deep(mark) {
  background: var(--color-warning-bg-subtle);
  color: var(--text-primary);
  border-radius: 2px;
  padding: 0 1px;
}
</style>
