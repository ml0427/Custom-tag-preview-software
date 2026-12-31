<script lang="ts">
import { api, type FileItem, type Item, type Tag } from '../api';
import { nativeImage } from '../platform';

// Read the selected file directly. Search must never call ensureThumbCache
// or ask Windows to generate a thumbnail for an unrelated file format.
export async function readPanePreview(file: FileItem, item: Item | undefined, searchOnly: boolean) {
  if (file.isDir || file.settling || item?.existsOnDisk === false) return '';
  if (!searchOnly && (!item || item.managed === false) && !item?.coverCachePath) {
    return await nativeImage(file.path, 512).catch(() => '') || nativeImage(file.path, 128, true);
  }
  const ext = (file.extension || file.name.split('.').pop() || '').toLowerCase();
  if (['jpg', 'jpeg', 'png', 'gif', 'webp', 'bmp'].includes(ext)) {
    return api.getImageBase64ByPath(file.path);
  }
  if (ext === 'zip' || ext === 'cbz') {
    if (item?.coverCachePath) return api.getArchiveImageBase64ByPath(file.path, item.coverCachePath);
    return api.getZipCoverByPath(file.path);
  }
  return searchOnly ? '' : nativeImage(file.path, 512);
}
</script>

<script setup lang="ts">
import { useTagVisibility } from '../composables/useTagVisibility'
import { computed, ref, watch } from 'vue';
import AppIcon from './AppIcon.vue';
import { pathKey } from '../utils/pathKey';
import { formatSize } from '../utils/format';

const showTags = useTagVisibility()
const props = defineProps<{
  editing: boolean;
  files: FileItem[];
  itemByPath: Map<string, Item>;
  searchOnly: boolean;
}>();
const emit = defineEmits<{ (e: 'tagClick', tag: Tag): void }>();
const file = computed(() => props.files.length === 1 ? props.files[0] : undefined);
const lookup = (f: FileItem) => props.itemByPath.get(pathKey(f.path)) ?? props.itemByPath.get(f.path);
const item = computed(() => file.value && lookup(file.value));
const sizeText = (size?: number | null) => size == null ? '—' : size === 0 ? '0 B' : formatSize(size);
const date = computed(() => {
  const seconds = file.value?.modifiedSeconds ?? item.value?.fileModifiedAt;
  return file.value?.modifiedTime || (seconds == null ? '—' : new Date(seconds * 1000).toLocaleString('zh-TW'));
});
const summary = computed(() => {
  let folders = 0;
  let bytes = 0;
  let unknown = 0;
  props.files.forEach(f => {
    const record = lookup(f);
    const size = f.fileSize ?? record?.fileSize;
    if (f.isDir) folders++;
    else if (size == null) unknown++;
    else bytes += size;
  });
  return { folders, count: props.files.length - folders, bytes, unknown };
});
const icon = ref('');
const preview = ref('');
const loading = ref(false);
const message = computed(() => {
  if (item.value?.existsOnDisk === false) return '找不到項目，請確認原始位置。';
  if (file.value?.settling) return '正在等待檔案寫入完成…';
  if (file.value?.isDir) return '開啟資料夾即可瀏覽內容。';
  return loading.value ? '正在載入預覽…' : '此檔案目前無法預覽。';
});

watch([
  () => file.value?.path, () => file.value?.fileSize, () => file.value?.modifiedTime,
  () => file.value?.modifiedSeconds, () => file.value?.settling, () => item.value?.coverCachePath, () => item.value?.managed,
  () => item.value?.existsOnDisk, () => item.value?.fileModifiedAt, () => props.searchOnly,
], (_, __, onCleanup) => {
  icon.value = preview.value = '';
  loading.value = false;
  const selected = file.value;
  const record = item.value;
  if (!selected || selected.settling || record?.existsOnDisk === false) return;
  let active = true;
  loading.value = !selected.isDir;
  // Avoid opening every intermediate selection during keyboard navigation.
  const timer = setTimeout(() => {
    void nativeImage(selected.path, 48, true).then(url => {
      if (active) icon.value = url;
    }).catch(() => {});
    if (!loading.value) return;
    void readPanePreview(selected, record, props.searchOnly).then(url => {
      if (active) preview.value = url;
    }).catch(() => {}).finally(() => {
      if (active) loading.value = false;
    });
  }, 90);
  onCleanup(() => { active = false; clearTimeout(timer); });
}, { immediate: true });
</script>

<template>
  <div class="info-pane">
    <template v-if="file">
      <div v-if="!file.isDir" class="preview" :aria-busy="loading">
        <img v-if="preview" :key="preview.slice(-48)" :src="preview" :alt="file.name + ' 預覽'" @error="preview = ''" />
        <p v-else role="status">{{ message }}</p>
      </div>
      <div class="identity">
        <img v-if="icon" :src="icon" alt="" @error="icon = ''" />
        <AppIcon v-else-if="file.isDir" name="folder" :size="32" />
        <svg v-else width="32" height="32" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linejoin="round" aria-hidden="true">
          <path d="M5 2h9l5 5v15H5zM14 2v6h5M8 13h8M8 17h6" />
        </svg>
        <h3>{{ file.name }}</h3>
      </div>
      <p v-if="file.isDir && item?.existsOnDisk === false" role="status">{{ message }}</p>
      <dl v-if="!editing">
        <dt>類型</dt><dd>{{ file.isDir ? '資料夾' : file.extension ? file.extension.toUpperCase() + ' 檔案' : '檔案' }}</dd>
        <dt>大小</dt><dd>{{ file.isDir ? '—' : sizeText(file.fileSize ?? item?.fileSize) }}</dd>
        <dt>修改日期</dt><dd>{{ date }}</dd>
        <dt v-if="showTags">標籤</dt>
        <dd v-if="showTags" class="chips">
          <button v-for="tag in item?.tags" :key="tag.id" type="button" :title="'查看標籤 ' + tag.name"
            @click="emit('tagClick', tag)">{{ tag.name }}</button>
          <template v-if="!item?.tags.length">—</template>
        </dd>

        <dt>路徑</dt><dd>{{ file.path }}</dd>
      </dl>
    </template>
    <template v-else>
      <div class="identity">
        <AppIcon name="copy" :size="32" />
        <h3>已選取 {{ files.length }} 個項目</h3>
      </div>
      <dl>
        <dt>檔案</dt><dd>{{ summary.count }}</dd>
        <dt>資料夾</dt><dd>{{ summary.folders }}</dd>
        <dt>檔案大小</dt><dd>{{ summary.count > summary.unknown ? sizeText(summary.bytes) : '—' }}</dd>
      </dl>
      <p v-if="summary.unknown || summary.folders">僅計算已知的檔案大小，不含資料夾內容。</p>
    </template>
  </div>
</template>

<style scoped>
.info-pane { container-type: inline-size; padding: 14px 16px 0; overflow-wrap: anywhere; user-select: text; line-height: 1.55; }
h3, p, dl, dd { margin: 0; }
h3 { font-weight: 600; font-size: 1.05em; min-width: 0; }
p, dt { color: var(--content-secondary); }
.preview { display: grid; place-items: center; grid-template-columns: minmax(0, 1fr); background: var(--surface-canvas); border-radius: var(--radius-md); min-height: 112px; margin-bottom: 14px; text-align: center; }
.preview img { display: block; max-width: 100%; max-height: 38vh; object-fit: contain; }
.identity { display: flex; align-items: center; gap: 10px; padding-bottom: 15px; border-bottom: 1px solid var(--line-subtle); }
.identity img, .identity svg { flex: none; width: 32px; height: 32px; object-fit: contain; color: var(--accent); }
dl { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 12px 18px; padding-block: 16px; }
.chips { display: flex; flex-wrap: wrap; gap: 4px; }
.chips button { cursor: pointer; color: var(--accent); font: inherit; overflow-wrap: anywhere; max-width: 100%; border: none; background: var(--accent-bg-subtle); padding: 1px 7px; border-radius: var(--radius-sm); }
.chips button:hover { text-decoration: underline; }
@container (width < 240px) {
  dl { grid-template-columns: minmax(0, 1fr); gap: 4px; }
  dd { margin-bottom: 8px; }
}
</style>
