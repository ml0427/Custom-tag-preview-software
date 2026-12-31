<script setup lang="ts">
import { ref, nextTick } from 'vue'
import QuickTagPane from './QuickTagPane.vue'
import { applyTags } from '../tagGroups'
import AppIcon from './AppIcon.vue'
import DirTreeNode from './DirTreeNode.vue'
import ComicSlideReader from './ComicSlideReader.vue'
import FolderManagement from './FolderManagement.vue'
import { useToast } from '../composables/useToast'
import { favorites, pin, pinned as contains, togglePin as toggle } from '../composables/useExplorer'
import { contextMenu as shellMenu, dragPaths, isFileDrag } from '../composables/useFileOperations'
import { api, type Item, type Tag } from '../api'
import { label } from '../utils/explorer'

defineProps<{
  selectedPath: string | null
  drives: string[]
  driveError?: string
}>()
const emit = defineEmits<{
  (event: 'select', path: string | null): void
  (event: 'openTab' | 'openWindow' | 'edit' | 'rules', path: string): void
  (event: 'rebuild', path?: string): void
}>()
const { show, confirm } = useToast()
const quickPane = ref<InstanceType<typeof QuickTagPane>>()
const editing = ref<Item | null>(null)
const catalog = ref<Tag[]>([])
const busy = ref(false)
async function loadQuickTags(path: string) {
  const [item, tags] = await Promise.all([api.getItemByPath(path), api.getTags()])
  if (!item) throw new Error('找不到資料夾')
  editing.value = item
  catalog.value = tags
}
async function changeTag(tag?: Tag | string, add = true) {
  const item = editing.value
  if (!item || busy.value) return
  busy.value = true
  try {
    if (!tag) {
      if (!(await confirm('清除「' + item.name + '」的全部標籤？'))) return
      await applyTags([item.path], [], 'clear')
    } else if (typeof tag === 'string') await applyTags([item.path], [], 'add', tag)
    else await applyTags([item.path], [tag.id], add ? 'add' : 'remove')
    if (editing.value === item) await loadQuickTags(item.path)
  } catch (error) {
    show(String(error), 'error')
  } finally {
    busy.value = false
  }
}
const reader = ref<Item | null>(null)
async function pinDrop(event: DragEvent) {
  const paths = dragPaths(event)
  const entries = await Promise.all(paths.map((path) => api.getItemByPath(path).catch(() => null)))
  const folders = entries.filter((item) => item?.itemType === 'folder').map((item) => item!.path)
  if (folders.length) pin(folders)
  else show('我的最愛只能釘選資料夾')
}
const menu = async ({ event, path }: { event: MouseEvent; path: string }) => {
  try {
    const action = await shellMenu([path], path, true, event)
    if (action === 'read') {
      reader.value = await api.getItemByPath(path)
      if (reader.value) await api.recordItemOpen(path)
    }
    if (action === 'quickTags') {
      await loadQuickTags(path)
      await nextTick()
      quickPane.value?.focus()
    }
    if (action === 'open') emit('select', path)
    if (action === 'openWindow' || action === 'openTab' || action === 'rules') emit(action, path)
    if (action === 'rebuild') emit('rebuild', path)
    if (action === 'rename') emit('edit', path)
    if (action === 'pin') toggle(path)
  } catch (error) {
    show('無法開啟選單：' + String(error), 'error')
  }
}
</script>

<template>
  <div class="explorer">
    <nav aria-label="目錄瀏覽">
      <h3 @dragover="isFileDrag($event) && $event.preventDefault()" @drop.prevent.stop="pinDrop">
        <AppIcon name="star" :size="14" />我的最愛
        <button
          v-if="selectedPath"
          :title="contains(selectedPath) ? '取消釘選目前目錄' : '釘選目前目錄'"
          @click="toggle(selectedPath)"
        >
          {{ contains(selectedPath) ? '取消釘選' : '釘選目前' }}
        </button>
      </h3>
      <p v-if="!favorites.length">在資料夾上按右鍵即可加入。</p>
      <DirTreeNode
        v-for="path in favorites"
        :key="'favorite:' + path"
        :path="path"
        :label="label(path)"
        favorite
        :depth="0"
        :selectedPath="selectedPath"
        isRoot
        @select="emit('select', $event)"
        @openTab="emit('openTab', $event)"
        @contextmenu="menu"
      />
      <h3><AppIcon name="folder" :size="14" />本機磁碟</h3>
      <p v-if="driveError">{{ driveError }}</p>
      <p v-else-if="!drives.length">尚未列出磁碟，可用 Ctrl+L 輸入路徑。</p>
      <DirTreeNode
        v-for="drive in drives"
        :key="'drive:' + drive"
        :path="drive"
        :label="drive"
        :depth="0"
        :selectedPath="selectedPath"
        isRoot
        @select="emit('select', $event)"
        @openTab="emit('openTab', $event)"
        @contextmenu="menu"
      />
    </nav>
    <ComicSlideReader v-if="reader" :item="reader" @close="reader = null" />
    <FolderManagement :selected-path="selectedPath" />
    <Teleport to="body">
      <div
        v-if="editing"
        class="tree-overlay workbench-modal"
        @click.self="!busy && (editing = null)"
        @keydown.stop
        @keydown.esc="!busy && (editing = null)"
      >
        <section class="folder-menu surface-popover" role="dialog" aria-modal="true" aria-label="快速貼標">
          <h3>
            {{ editing.name
            }}<button :disabled="busy" aria-label="關閉" @click="editing = null"><AppIcon name="x" /></button>
          </h3>
          <QuickTagPane
            ref="quickPane"
            :tags="catalog"
            :items="[editing]"
            :total="1"
            :busy="busy"
            @change="changeTag"
            @clear="changeTag()"
          />
        </section>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.explorer {
  display: flex;
  flex-direction: column;
  height: 100%;
  color: var(--content-primary);
}
h3,
button {
  display: flex;
  align-items: center;
  gap: 8px;
}
nav {
  flex: 1;
  min-height: 0;
  padding: 0 7px 12px;
  overflow: auto;
}
h3 {
  margin: 14px 2px 7px;
  gap: 4px;
  white-space: nowrap;
  font-size: clamp(12px, 0.78rem, 16px);
  line-height: 26px;
  color: var(--content-secondary);
}
p {
  font-size: 0.75rem;
  line-height: 1.5;
  color: var(--content-muted);
  margin: 4px 10px 16px;
  overflow-wrap: anywhere;
}
button {
  color: inherit;
  background: transparent;
  border: none;
  font: inherit;
  font-size: 0.8rem;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  cursor: pointer;
}
h3 button {
  font-size: clamp(11px, 0.7rem, 14px);
  margin-left: auto;
  padding: 0 2px;
  color: var(--accent);
}
.tree-overlay {
  position: fixed;
  inset: 0;
  display: grid;
  place-items: center;
  z-index: 1500;
  background: var(--bg-overlay-strong);
}
.folder-menu h3 {
  padding: 0 12px;
  overflow-wrap: anywhere;
}
button:hover {
  background: var(--surface-hover);
}
.folder-menu {
  width: min(94vw, 390px);
  padding: 5px;
  border: 1px solid var(--line-default);
  border-radius: var(--radius-md);
  background: var(--surface-raised);
  color: var(--content-primary);
  box-shadow: var(--shadow-popover);
  max-height: 80vh;
  overflow: auto;
}
</style>
