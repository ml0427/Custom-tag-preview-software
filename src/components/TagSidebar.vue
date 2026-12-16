<script setup lang="ts">
import { computed, ref, onMounted, onUnmounted } from 'vue';
import { type Tag } from '../api';
import { useToast } from '../composables/useToast';
import { useTags } from '../composables/useTags';
import TagItem from './TagItem.vue';
import { emptyFilter, groupKeys, tagGroups, toggleFilterTag, type TagFilter, type TagGroup } from '../utils/galleryFilters';

const props = defineProps<{ filter: TagFilter }>();
const emit = defineEmits<{
  (e: 'update:filter', filter: TagFilter): void;
  (e: 'changed', tags: Tag[]): void;
}>();
const activeGroup = ref<TagGroup>('all');
const groupByTag = computed(() => {
  const lookup = new Map<number, TagGroup>();
  for (const key of groupKeys) for (const id of props.filter[key]) lookup.set(id, key);
  return lookup;
});

const { confirm: confirmDialog } = useToast();
const {
  tags, tagCounts, searchQuery, filteredTags, hideEmptyTags,
  loadTags, createTag, renameTag, deleteTag, setTagColor
} = useTags();

const colorPickerTagId = ref<number | null>(null);
const isAddingTag = ref(false);
const newTagName = ref('');
const showTagMenu = ref(false);

const searchedTags = computed(() => {
  const q = searchQuery.value.trim().toLowerCase();
  if (!q) return tags.value;
  return tags.value.filter(tag => tag.name.toLowerCase().includes(q));
});

const hasHiddenSearchMatches = computed(() =>
  !!searchQuery.value.trim() &&
  hideEmptyTags.value &&
  searchedTags.value.length > 0 &&
  filteredTags.value.length === 0
);

const emptyStateTitle = computed(() => {
  if (hasHiddenSearchMatches.value) return '符合的標籤目前被隱藏';
  if (searchQuery.value.trim()) return '找不到符合的標籤';
  if (hideEmptyTags.value && tags.value.length > 0) return '目前沒有可顯示的標籤';
  return '還沒有建立標籤';
});

const emptyStateDescription = computed(() => {
  if (hasHiddenSearchMatches.value) return '關閉「隱藏沒有資料的標籤」後就能看到。';
  if (searchQuery.value.trim()) return `沒有標籤符合「${searchQuery.value.trim()}」`;
  if (hideEmptyTags.value && tags.value.length > 0) return '可到標籤選項關閉「隱藏沒有資料的標籤」。';
  return '下方可以新增第一個標籤。';
});

const toggleTagMenu = () => { showTagMenu.value = !showTagMenu.value; };
const closeTagMenu = () => { showTagMenu.value = false; };

const toggleColorPicker = (tagId: number) => {
  colorPickerTagId.value = colorPickerTagId.value === tagId ? null : tagId;
};

const closeColorPicker = () => { colorPickerTagId.value = null; };

const handleSelect = (id: number) => {
  emit('update:filter', toggleFilterTag(props.filter, activeGroup.value, id));
};

const handleRename = async (id: number, name: string) => {
  await renameTag(id, name);
  emit('changed', tags.value);
};

const handleColor = async (id: number, color: string | null) => {
  await setTagColor(id, color);
  emit('changed', tags.value);
};

defineExpose({ loadTags });

const submitAddTag = async () => {
  const name = newTagName.value.trim();
  if (name) { await createTag(name); emit('changed', tags.value); }
  isAddingTag.value = false;
  newTagName.value = '';
};

const handleDeleteTag = async (tag: Tag) => {
  if (!await confirmDialog(`確定刪除標籤「${tag.name}」？`)) return;
  await deleteTag(tag.id);
  emit('changed', tags.value);
};

const handleGlobalClick = (e: MouseEvent) => {
  if (!(e.target as HTMLElement).closest('.color-picker') && !(e.target as HTMLElement).closest('.tag-dot')) {
    closeColorPicker();
  }
  if (!(e.target as HTMLElement).closest('.tag-menu-wrap')) {
    closeTagMenu();
  }
};

onMounted(() => {
  loadTags();
  document.addEventListener('click', handleGlobalClick);
});

onUnmounted(() => {
  document.removeEventListener('click', handleGlobalClick);
});
</script>

<template>
  <div class="panel">
    <div class="panel-header">
      <div>
        <h2>標籤篩選</h2>
      </div>
      <span class="panel-count">{{ tags.length }}</span>
    </div>

    <div class="search-box">
      <input
        v-model="searchQuery"
        class="search-input"
        placeholder="搜尋標籤..."
      />
      <div class="tag-menu-wrap">
        <button class="tag-menu-btn" @click.stop="toggleTagMenu" title="標籤選項">⋮</button>
        <div v-if="showTagMenu" class="tag-menu-dropdown" @click.stop>
          <label class="tag-menu-item">
            <input type="checkbox" v-model="hideEmptyTags" />
            <span>隱藏沒有資料的標籤</span>
          </label>
        </div>
      </div>
    </div>

    <div class="condition-group" role="group" aria-label="點選標籤時套用的條件">
      <button v-for="key in groupKeys" :key="key" type="button"
        :aria-pressed="activeGroup === key" @click="activeGroup = key">
        {{ tagGroups[key] }}
      </button>
    </div>
    <div class="condition-help">
      <span>再點同組標籤可移除</span>
      <button v-if="groupByTag.size" type="button" @click="emit('update:filter', emptyFilter())">清除標籤</button>
    </div>

    <ul class="tag-list" @click.stop>
      <li v-if="filteredTags.length === 0" class="tag-empty-state">
        <strong>{{ emptyStateTitle }}</strong>
        <span>{{ emptyStateDescription }}</span>
      </li>
      <TagItem
        v-for="tag in filteredTags"
        :key="tag.id"
        :tag="tag"
        :count="tagCounts.get(tag.id)"
        :group="groupByTag.get(tag.id)"
        :isColorPickerOpen="colorPickerTagId === tag.id"
        @select="handleSelect"
        @rename="handleRename"
        @delete="handleDeleteTag"
        @setColor="handleColor(tag.id, $event)"
        @toggleColorPicker="toggleColorPicker(tag.id)"
      />
    </ul>

    <div class="panel-footer">
      <div v-if="isAddingTag" class="add-tag-row">
        <input
          v-model="newTagName"
          class="tag-rename-input"
          placeholder="新標籤名稱"
          @keydown.enter="!$event.isComposing && submitAddTag()"
          @keydown.esc="isAddingTag = false"
          @blur="submitAddTag"
          autofocus
        />
        <button class="icon-btn confirm" @mousedown.prevent="submitAddTag">✓</button>
      </div>
      <button v-else class="btn-add-tag" @click="isAddingTag = true">＋ 新增標籤</button>
    </div>
  </div>
</template>

<style scoped>
.panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
}

.panel-header {
  padding: 20px 16px 16px;
  border-bottom: 1px solid var(--line-default);
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.panel-header h2 {
  margin: 0;
  color: var(--content-primary);
  font-family: var(--font-jp);
  font-size: 1rem;
  font-weight: 600;
  letter-spacing: -0.01em;
}

.panel-count {
  min-width: 26px;
  height: 22px;
  padding: 0 7px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  background: var(--accent-bg-subtle);
  border: 1px solid var(--accent-border);
  border-radius: var(--radius-pill);
  font-family: var(--font-mono);
  font-size: 12px;
}

.search-box {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 8px 12px 4px;
  flex-shrink: 0;
}

.tag-menu-wrap {
  position: relative;
  flex-shrink: 0;
}

.tag-menu-btn {
  background: transparent;
  border: none;
  color: var(--text-secondary);
  cursor: pointer;
  font-size: 1rem;
  padding: 4px 6px;
  border-radius: 4px;
  line-height: 1;
  transition: background 0.15s;
}
.tag-menu-btn:hover {
  background: var(--bg-overlay-soft);
  color: var(--text-primary);
}

.tag-menu-dropdown {
  position: absolute;
  top: 100%;
  right: 0;
  margin-top: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  box-shadow: var(--shadow-popover);
  padding: 4px;
  z-index: 100;
  min-width: 200px;
}

.tag-menu-item {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 10px;
  cursor: pointer;
  font-size: 0.85rem;
  color: var(--text-primary);
  border-radius: 4px;
  transition: background 0.15s;
  user-select: none;
}
.tag-menu-item:hover {
  background: var(--bg-overlay-soft);
}
.tag-menu-item input[type="checkbox"] {
  accent-color: var(--accent);
  cursor: pointer;
}

.condition-group {
  margin: 7px 12px;
  padding: 3px;
  display: flex;
  gap: 2px;
  border-radius: var(--radius-md);
  background: var(--surface-canvas);
}
.condition-group button, .condition-help button {
  border: none;
  border-radius: var(--radius-sm);
  font-family: inherit;
  background: transparent;
  color: var(--content-secondary);
  cursor: pointer;
}
.condition-group button { flex: 1 0 auto; min-height: 30px; padding-inline: 3px; font-size: 13px; }
.condition-group [aria-pressed="true"] { background: var(--accent); color: var(--text-on-accent); }
.condition-help {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  color: var(--content-secondary);
  font-size: 12px;
  padding: 0 13px 9px;
}
.condition-help button { font-size: inherit; color: var(--accent); padding: 2px; }
.condition-help button:hover { text-decoration: underline; }

.search-input {
  width: 100%;
  min-width: 0;
  box-sizing: border-box;
  background: var(--bg-input);
  border: 1px solid var(--border-default);
  border-radius: 6px;
  color: var(--text-primary);
  padding: 6px 10px;
  font-size: 0.85rem;
  outline: none;
  transition: border-color 0.2s;
  font-family: var(--font-mono);
}

.search-input::placeholder { color: var(--text-secondary); }
.search-input:focus { border-color: var(--accent); }

.tag-list {
  list-style: none;
  overflow-y: auto;
  flex: 1;
  min-height: 0;
  padding: 0 12px 12px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.tag-empty-state {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 18px 10px;
  color: var(--text-tertiary);
  border: 1px dashed var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-overlay-soft);
}

.tag-empty-state strong {
  color: var(--text-secondary);
  font-size: 0.84rem;
  font-weight: 600;
}

.tag-empty-state span {
  font-size: 0.76rem;
  line-height: 1.5;
}

.tag-list::-webkit-scrollbar { width: 4px; }
.tag-list::-webkit-scrollbar-thumb { background: var(--bg-overlay-strong); border-radius: 10px; }

.panel-footer {
  padding: 12px 14px 14px;
  border-top: 1px solid var(--line-default);
  flex-shrink: 0;
}

.btn-add-tag {
  width: 100%;
  padding: 8px;
  border-radius: var(--radius-sm);
  font-size: 0.85rem;
  font-weight: 500;
  min-height: var(--control-height-md);
  background: var(--surface-raised);
  border: 1px solid var(--line-default);
  color: var(--content-secondary);
  cursor: pointer;
  transition: all 0.15s;
}
.btn-add-tag:hover {
  background: var(--accent-bg-subtle);
  border-color: var(--accent);
  color: var(--accent-hover);
}

.add-tag-row {
  display: flex;
  align-items: center;
  gap: 4px;
}

.tag-rename-input {
  flex: 1;
  background: var(--bg-input);
  border: 1px solid var(--accent);
  border-radius: 4px;
  color: var(--text-primary);
  padding: 3px 6px;
  font-size: 0.85rem;
  outline: none;
  min-width: 0;
}

.icon-btn {
  background: transparent;
  border: none;
  cursor: pointer;
  font-size: 0.85rem;
  padding: 2px 4px;
  border-radius: 4px;
  opacity: 0.7;
  transition: opacity 0.15s, background 0.15s;
  line-height: 1;
}
.icon-btn:hover { opacity: 1; background: var(--bg-overlay-strong); }
.icon-btn.confirm { color: var(--color-success); }
</style>
