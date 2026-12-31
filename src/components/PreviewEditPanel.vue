<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { api, type Item, type Tag } from '../api';
import { useItemTypes } from '../composables/useItemTypes';
import { useTagManager } from '../composables/useTagManager';
import { useToast } from '../composables/useToast';
import { useRenameTagSync } from '../composables/useRenameTagSync';
import { getPreviewEditCapabilities } from '../utils/previewEdit';
import { folderMode, type Mode } from '../folderPolicy';
import { parentOf } from '../utils/explorer';
import ScanWizardModal from './ScanWizardModal.vue';
import TagEditorField from './TagEditorField.vue';

const props = defineProps<{
  item: Item;
  allTags: Tag[];
}>();

const emit = defineEmits<{
  (e: 'updated'): void;
  (e: 'tagsChanged'): void;
}>();

const { show: showToast } = useToast();
const { syncTagsAfterRename } = useRenameTagSync();
const { itemTypes, load: loadItemTypes, getTypeConfig } = useItemTypes();

const editName = ref('');
const editNote = ref('');
const originalNote = ref('');
const editCategory = ref('default');
const isSavingName = ref(false);
const isSavingNote = ref(false);
const isSavingCategory = ref(false);
const isLoadingImages = ref(false);
const zipImages = ref<string[]>([]);
const isSettingCover = ref(false);
const rulesOpen = ref(false);

const mode = ref<Mode>();
const modeError = ref('');
const capabilities = computed(() => getPreviewEditCapabilities(props.item, mode.value));
const selectedCategoryConfig = computed(() => getTypeConfig(editCategory.value));

const {
  localTags,
  tagInput,
  suggestions: tagInputSuggestions,
  showSuggestions: showTagInputSuggestions,
  initTags,
  onInputChange: onTagInputChange,
  submitInput: submitTagInput,
  selectSuggestion: selectTagSuggestion,
  removeTagById: removeTag,
  hideSuggestions: hideTagSuggestions,
} = useTagManager({
  getEntityId: () => capabilities.value.canEditTags && !isSavingName.value ? props.item.id : null,
  addTag: (id, tagId) => api.tagItem(id, tagId),
  removeTag: (id, tagId) => api.untagItem(id, tagId),
  onUpdated: () => {
    emit('updated');
    emit('tagsChanged');
  },
});

const handleTagInputUpdate = (value: string) => {
  tagInput.value = value;
  onTagInputChange();
};

watch(() => props.item, async (item, previous, onCleanup) => {
  const changed = item.path !== previous?.path;
  initTags(item.tags);
  if (changed) {
    mode.value = undefined;
    rulesOpen.value = false;
    tagInput.value = '';
    showTagInputSuggestions.value = false;
  }
  if (changed || editName.value === previous?.name) editName.value = item.name;
  if (changed || editCategory.value === (previous?.category ?? 'default')) editCategory.value = item.category ?? 'default';
  // 保留開始編輯時的備註，讓後端能辨識其他視窗的變更。
  const note = item.note ?? '';
  if (changed || editNote.value === originalNote.value || editNote.value === note) {
    originalNote.value = editNote.value = note;
  }

  let current = true;
  onCleanup(() => { current = false; });
  const dir = item.itemType === 'folder' ? item.path : parentOf(item.path);
  modeError.value = '';
  try {
    const result = dir && item.existsOnDisk !== false ? await folderMode(dir) : null;
    if (current) mode.value = result?.mode ?? 'browse';
  } catch (e) {
    if (current) {
      mode.value = 'browse';
      modeError.value = '無法確認資料夾管理模式：' + String(e);
    }
  }
}, { immediate: true });

watch(() => capabilities.value.canEditCategory, enabled => {
  if (enabled) void loadItemTypes().catch(e => showToast('無法讀取類別：' + String(e), 'error'));
}, { immediate: true });

watch([() => capabilities.value.canEditCoverImages, () => props.item.path, () => props.item.fileModifiedAt], async ([enabled], _, onCleanup) => {
  zipImages.value = [];
  isLoadingImages.value = enabled;
  if (!enabled) return;
  let current = true;
  onCleanup(() => { current = false; });
  try {
    const images = await api.getItemImages(props.item.id);
    if (current) zipImages.value = images;
  } catch {
    if (current) showToast('圖片載入失敗', 'error');
  } finally {
    if (current) isLoadingImages.value = false;
  }
}, { immediate: true });

const saveName = async () => {
  const newName = editName.value.trim();
  if (!capabilities.value.canEditName || !newName || newName === props.item.name || isSavingName.value) return;
  isSavingName.value = true;
  try {
    const item = props.item;
    const renamed = await api.renameItem(item.id, newName);
    showToast('名稱已更新', 'success');
    editName.value = renamed.name;
    if (mode.value === 'full') await syncTagsAfterRename(item, renamed);
    emit('updated');
    emit('tagsChanged');
  } catch (e) {
    showToast('儲存名稱失敗: ' + String(e), 'error');
  } finally {
    isSavingName.value = false;
  }
};

const saveNote = async () => {
  if (!capabilities.value.canEditNote || isSavingNote.value || editNote.value === originalNote.value) return;
  const newNote = editNote.value.trim();
  if (newNote === originalNote.value) return;
  isSavingNote.value = true;
  try {
    await api.setItemNote(props.item.id, newNote, originalNote.value);
    originalNote.value = editNote.value = newNote;
    showToast('備註已更新', 'success');
    emit('updated');
  } catch (e) {
    showToast('儲存備註失敗: ' + String(e), 'error');
  } finally {
    isSavingNote.value = false;
  }
};

const saveCategory = async () => {
  if (!capabilities.value.canEditCategory || isSavingCategory.value) return;
  isSavingCategory.value = true;
  try {
    await api.setItemCategory(props.item.id, editCategory.value);
    const type = itemTypes.value.find(t => t.name === editCategory.value);
    if (type?.tagRules?.length) {
      await api.applyRulesToItem(props.item.id, type.tagRules);
    }
    showToast('類別已更新', 'success');
    emit('updated');
    emit('tagsChanged');
  } catch (e) {
    showToast('儲存類別失敗: ' + String(e), 'error');
    editCategory.value = props.item.category ?? 'default';
  } finally {
    isSavingCategory.value = false;
  }
};

const handleSetCover = async (imagePath: string) => {
  if (!capabilities.value.canEditCoverImages || isSettingCover.value) return;
  isSettingCover.value = true;
  try {
    await api.setItemCover(props.item.id, imagePath);
    showToast('封面已更新', 'success');
    emit('updated');
  } catch (e) {
    showToast('封面更新失敗: ' + String(e), 'error');
  } finally {
    isSettingCover.value = false;
  }
};
</script>

<template>
  <div class="preview-edit-panel" :inert="isSavingName" :aria-busy="isSavingName">
    <p v-if="!capabilities.canEditName" class="hint-line" role="status">找不到原始項目，無法編輯。</p>
    <p v-else-if="modeError" class="hint-line" role="alert">{{ modeError }}</p>
    <p v-else-if="!mode" class="hint-line" role="status">正在確認資料夾管理模式…</p>
    <p v-else-if="mode === 'browse'" class="hint-line" role="status">
      目前為純瀏覽。請在「資料夾管理」啟用「僅儲存標籤」或「完整管理」，才能編輯標籤、備註與封面。
    </p>
    <section class="edit-section">
      <h3>基本資料</h3>
      <label class="field-block">
        <span>名稱</span>
        <input
          v-model="editName"
          class="edit-input"
          :disabled="!mode || !capabilities.canEditName || isSavingName"
          @blur="saveName"
          @keydown.enter="!$event.isComposing && saveName()"
        />
      </label>

      <label v-if="capabilities.canEditNote" class="field-block">
        <span>備註</span>
        <textarea
          v-model="editNote"
          class="edit-input edit-textarea"
          :disabled="isSavingNote"
          rows="3"
          placeholder="輸入備註..."
          @blur="saveNote"
        ></textarea>
      </label>

      <label v-if="capabilities.canEditCategory" class="field-block">
        <span>類別</span>
        <div class="category-row">
          <span class="category-icon">{{ selectedCategoryConfig.icon }}</span>
          <select v-model="editCategory" class="edit-input" :disabled="isSavingCategory">
            <option v-for="type in itemTypes" :key="type.name" :value="type.name">
              {{ type.icon }} {{ type.displayName }}
            </option>
          </select>
        </div>
      </label>

      <button
        v-if="capabilities.canEditCategory"
        class="panel-btn primary"
        type="button"
        :disabled="isSavingCategory"
        @click="saveCategory"
      >
        {{ isSavingCategory ? '儲存中...' : '儲存類別' }}
      </button>
    </section>

    <section v-if="capabilities.canEditTags" class="edit-section">
      <TagEditorField
        :tags="localTags"
        :tagInput="tagInput"
        :suggestions="tagInputSuggestions"
        :showSuggestions="showTagInputSuggestions"
        @update:tagInput="handleTagInputUpdate"
        @remove="removeTag"
        @submit="submitTagInput"
        @selectSuggestion="selectTagSuggestion"
        @blur="hideTagSuggestions"
      />
    </section>

    <section v-if="capabilities.canEditFolderRules" class="edit-section">
      <h3>自動化</h3>
      <button class="panel-btn" type="button" @click="rulesOpen = true">設定資料夾規則…</button>
      <ScanWizardModal v-if="rulesOpen" :path="item.path" @close="rulesOpen = false" @applied="emit('updated'); emit('tagsChanged')" />
    </section>

    <section v-if="capabilities.canEditCoverImages" class="edit-section">
      <h3>封面</h3>
      <p v-if="isLoadingImages" class="hint-line">載入圖片中...</p>
      <p v-else-if="!zipImages.length" class="hint-line">此檔案沒有可選的內部圖片。</p>
      <div v-else class="image-list">
        <div v-for="image in zipImages" :key="image" class="image-row">
          <span>{{ image }}</span>
          <button class="panel-btn compact" type="button" :disabled="isSettingCover" @click="handleSetCover(image)">
            設為封面
          </button>
        </div>
      </div>
    </section>
  </div>
</template>

<style scoped>
.preview-edit-panel {
  flex: none;
  min-width: 0;
  padding: 14px 16px 18px;
  overflow-wrap: anywhere;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.edit-section {
  min-width: 0;
  padding: 12px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  background: var(--surface-raised);
  border: 1px solid var(--line-subtle);
  border-radius: var(--radius-md);
}

.edit-section h3, .edit-section :deep(.tag-editor h3) {
  font-family: inherit;
  font-size: max(12px, 0.82rem);
  font-weight: 600;
  letter-spacing: normal;
  color: var(--content-primary);
}

.edit-section :deep(.tag-editor h3) { margin-bottom: 8px; }
.edit-section :deep(.edit-tag) { max-width: 100%; white-space: normal; font-size: max(12px, 0.78rem); }

.field-block {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.field-block span {
  min-width: 0;
  color: var(--text-secondary);
  font-size: 0.78rem;
}

.edit-input {
  width: 100%;
  min-width: 0;
  box-sizing: border-box;
  padding: 8px 10px;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-input);
  color: var(--text-primary);
  font-size: 0.86rem;
  font-family: inherit;
  outline: none;
}

.edit-input:focus {
  border-color: var(--accent);
}

.edit-input:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.edit-textarea {
  resize: vertical;
  line-height: 1.5;
}

.category-row {
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
}

.category-icon {
  flex: 0 0 auto;
  font-size: 1.25rem;
}

.panel-btn {
  min-width: 0;
  padding: 8px 10px;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-overlay-soft);
  color: var(--text-primary);
  font-size: 0.82rem;
  cursor: pointer;
  transition: background 0.15s, border-color 0.15s, color 0.15s;
}

.panel-btn.primary {
  border-color: var(--accent);
  background: var(--accent);
  color: var(--text-on-accent);
}

.panel-btn.compact {
  flex: 0 0 auto;
  font-size: 0.76rem;
  padding: 5px 8px;
}

.panel-btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.panel-btn:hover:not(:disabled) {
  border-color: var(--accent);
  background: var(--accent-bg-subtle);
  color: var(--accent);
}

.panel-btn.primary:hover:not(:disabled) {
  background: var(--accent-hover);
  color: var(--text-on-accent);
}

.hint-line {
  margin: 0;
  color: var(--text-tertiary);
  font-size: 0.82rem;
  line-height: 1.5;
}

.image-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.image-row {
  min-width: 0;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-overlay-soft);
}

.image-row span {
  min-width: 0;
  flex: 1;
  color: var(--text-secondary);
  font-size: 0.78rem;
  overflow-wrap: anywhere;
}
</style>
