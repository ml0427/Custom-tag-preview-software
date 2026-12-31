<script setup lang="ts">
import { useTagVisibility } from '../composables/useTagVisibility'
const showTags = useTagVisibility()
import { computed, ref, watch } from 'vue';
import type { FileItem, Item, Tag } from '../api';
import AppIcon from './AppIcon.vue';
import ExplorerInfoPane from './ExplorerInfoPane.vue';
import PreviewEditPanel from './PreviewEditPanel.vue';
import QuickTagPane from './QuickTagPane.vue';

const props = defineProps<{
  files: FileItem[];
  items: Item[];
  itemByPath: Map<string, Item>;
  allTags: Tag[];
  searchOnly: boolean;
  busy: boolean;
  hidden: boolean;
  editing: boolean;
  quick: boolean;
}>();
const emit = defineEmits<{
  (e: 'tagClick', tag: Tag): void;
  (e:'clear'):void;
  (e: 'change', tag: Tag | string, add: boolean): void;
  (e: 'open', path: string): void;
  (e: 'edit' | 'updated' | 'tagsChanged' | 'close'): void;
}>();

const body = ref<HTMLElement>();
const quickTags = ref<InstanceType<typeof QuickTagPane>>();
const single = computed(() => props.files.length === 1 ? props.files[0] : undefined);
const item = computed(() => single.value && props.items.length === 1 ? props.items[0] : undefined);
const ready = computed(() => !props.hidden && props.files.length > 0 &&
  props.files.length === props.items.length && !props.files.some(f => f.settling) &&
  !props.items.some(i => i.existsOnDisk === false));
const quickOnly = computed(() => props.quick && showTags.value);
const editing = computed(() => !quickOnly.value && props.editing && !!item.value && ready.value);
const multiple = computed(() => props.files.length > 1);
const title = computed(() => quickOnly.value ? (multiple.value ? '批次貼標' : '快速貼標') : '預覽');
const paneLabel = computed(() => quickOnly.value ? title.value : '預覽窗格');
watch([() => single.value?.path, editing, multiple, quickOnly], () => body.value?.scrollTo(0, 0), { flush: 'post' });
defineExpose({ focusTags: () => quickTags.value?.focus() });
</script>

<template>
  <aside class="preview-pane inspector-panel" :aria-label="paneLabel">
    <header>
      <h2>{{ title }}</h2>
      <button v-if="quickOnly && ready && items.some(entry => entry.tags.length)" class="clear-all"
        type="button" :disabled="busy" @click="emit('clear')">清除全部標籤…</button>
      <button v-if="!quickOnly && single && !single.isDir && !single.settling && item?.existsOnDisk !== false"
        type="button" @click="emit('open', single.path)">開啟</button>
      <button v-if="!quickOnly && single && ready" type="button" class="edit" :aria-pressed="editing"
        @click="emit('edit')">{{ editing ? '完成' : '編輯' }}</button>
      <button type="button" class="close" :title="'關閉' + paneLabel" :aria-label="'關閉' + paneLabel" @click="emit('close')">
        <AppIcon name="x" :size="16" />
      </button>
    </header>

    <div v-if="!files.length" class="empty">
      <AppIcon name="panel-right" :size="32" />
      <p>{{ hidden ? '選取的項目目前未顯示' : quickOnly ? '選取檔案或資料夾以貼標' : '選取檔案或資料夾以預覽' }}</p>
    </div>
    <div v-else ref="body" class="body">
      <ExplorerInfoPane v-if="!quickOnly" :files="files" :itemByPath="itemByPath" :searchOnly="searchOnly"
        :editing="editing" @tagClick="emit('tagClick', $event)" />
      <PreviewEditPanel v-if="editing && item" :key="item.path" :item="item" :allTags="allTags"
        @updated="emit('updated')" @tagsChanged="emit('tagsChanged')" />
      <QuickTagPane v-else-if="showTags && (multiple || quick) && ready" ref="quickTags"
        :tags="allTags" :items="items" :total="files.length" :busy="busy" :hide-heading="quickOnly"
        @clear="emit('clear')" @change="(tag, add) => emit('change', tag, add)" />
      <p v-else-if="hidden" class="notice">請先取消未顯示的選取項目。</p>
      <p v-else-if="quickOnly && !ready" class="notice">選取的項目尚未就緒，暫時無法貼標。</p>
      <p v-else-if="!ready && multiple" class="notice">部分項目尚未就緒，暫時無法批次貼標。</p>
    </div>
  </aside>
</template>

<style scoped>
.preview-pane {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-width: 0;
  color: var(--content-primary);
  background: var(--surface-panel);
  font-size: clamp(13px, .86rem, 19px);
}
header { display: flex; align-items: center; padding: 8px 10px 8px 16px; gap: 4px; border-bottom: 1px solid var(--line-subtle); }
.clear-all { font-size: .8em; color: var(--color-danger); }
h2 { font-size: 1em; font-weight: 600; margin: 0 auto 0 0; }
button {
  display: inline-flex;
  justify-content: center;
  align-items: center;
  font: inherit;
  border-radius: var(--radius-sm);
  padding: 0 8px;
  min-height: 30px;
  border: 0;
  color: inherit;
  background: transparent;
}
button:hover { background: var(--surface-hover); }
button:focus-visible { outline: 2px solid var(--accent); }
.edit { color: var(--accent); }
.edit[aria-pressed="true"] { background: var(--accent-bg-subtle); }
.body { flex: 1; overflow: auto; min-height: 0; overflow-wrap: anywhere; }
.empty { flex: 1; display: grid; justify-items: center; align-content: center; gap: 12px; text-align: center; }
.empty, .notice { padding: 16px; color: var(--content-secondary); }
</style>
