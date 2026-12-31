<script setup lang="ts">
import { ref } from 'vue';
import AppIcon from './AppIcon.vue';
import DirTreeNode from './DirTreeNode.vue';
import FolderManagement from './FolderManagement.vue';
import { useItemTypes } from '../composables/useItemTypes'
import { useFolderRuleActions } from '../composables/useFolderRuleActions'
import { useContextMenu } from '../composables/useContextMenu';
import { useToast } from '../composables/useToast';
import { favorites, pin, pinned as contains, togglePin as toggle } from '../composables/useExplorer'
import { contextMenu as shellMenu, dragPaths, isFileDrag } from '../composables/useFileOperations'
import { api } from '../api'
import { label } from '../utils/explorer'

defineProps<{
  selectedPath: string | null;
  drives: string[];
  driveError?: string;
}>();
const emit = defineEmits<{
  (event:'select',path:string|null): void;
  (event:'openTab'|'openWindow'|'edit'|'rules',path:string):void;
  (event: 'rebuild', path?: string): void;
}>();
const { show } = useToast();
const management = ref<InstanceType<typeof FolderManagement>>();
async function pinDrop(event: DragEvent) {
  const paths = dragPaths(event)
  const entries = await Promise.all(paths.map(path => api.getItemByPath(path).catch(() => null)))
  const folders = entries.filter(item => item?.itemType === 'folder').map(item => item!.path)
  if (folders.length) pin(folders)
  else show('快速存取只能釘選資料夾')
}
const { contextMenu, contextMenuRef, showContextMenu, hideContextMenu } = useContextMenu<string>();
void contextMenuRef; // Vue binds this ref by name on the teleported menu.
const { itemTypes } = useItemTypes()
const { applyRulesForTarget } = useFolderRuleActions(undefined, () => itemTypes.value, show, hideContextMenu)
const menu = async ({ event, path }: { event: MouseEvent; path: string }) => {
  try {
    const action = await shellMenu([path], path, true)
    if (action === 'fallback') return showContextMenu(event,path)
    if (action === 'open') emit('select',path)
    if (action === 'openWindow' || action === 'openTab' || action === 'rules') emit(action,path)
    if (action === 'rebuild') emit('rebuild',path)
    if (action === 'applyRules') await applyRulesForTarget({path})
    if (action === 'editTags' || action === 'rename') emit('edit',path)
    if (action === 'pin') toggle(path)
  } catch (error) { show('無法開啟選單：' + String(error),'error') }
}
</script>

<template>
  <div class="explorer" @keydown.esc="hideContextMenu">
    <nav aria-label="目錄瀏覽">
      <h3 @dragover="isFileDrag($event) && $event.preventDefault()" @drop.prevent.stop="pinDrop">
        <AppIcon name="star" :size="14" />快速存取
        <button v-if="selectedPath" :title="contains(selectedPath) ? '取消釘選目前目錄' : '釘選目前目錄'"
          @click="toggle(selectedPath)">{{ contains(selectedPath) ? '取消釘選' : '釘選目前' }}</button>
      </h3>
      <p v-if="!favorites.length">在資料夾上按右鍵即可加入。</p>
      <DirTreeNode v-for="path in favorites" :key="'favorite:' + path" :path="path" :label="label(path)" favorite
        :depth="0" :selectedPath="selectedPath" isRoot @select="emit('select', $event)" @openTab="emit('openTab',$event)" @contextmenu="menu" />
      <h3><AppIcon name="folder" :size="14" />本機磁碟</h3>
      <p v-if="driveError">{{ driveError }}</p>
      <p v-else-if="!drives.length">尚未列出磁碟，可用 Ctrl+L 輸入路徑。</p>
      <DirTreeNode v-for="drive in drives" :key="'drive:' + drive" :path="drive" :label="drive"
        :depth="0" :selectedPath="selectedPath" isRoot @select="emit('select', $event)" @openTab="emit('openTab',$event)" @contextmenu="menu" />
    </nav>
    <FolderManagement ref="management" :selected-path="selectedPath" />
    <Teleport to="body">
      <div v-if="contextMenu.visible && contextMenu.item" ref="contextMenuRef" class="folder-menu surface-popover"
        :style="{ left: contextMenu.x + 'px', top: contextMenu.y + 'px' }">
        <button @click="emit('select', contextMenu.item!)">開啟資料夾</button>
        <button @click="management?.open(contextMenu.item!)">資料夾管理…</button>
        <button @click="toggle(contextMenu.item!)">{{ contains(contextMenu.item) ? '從快速存取移除' : '加入快速存取' }}</button>
        <button @click="emit('edit', contextMenu.item!)">編輯標籤與備註…</button>
        <button @click="emit('rules', contextMenu.item!)">設定資料夾規則…</button>
        <button @click="emit('rebuild', contextMenu.item!)">重建此目錄的標籤索引…</button>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.explorer { display: flex; flex-direction: column; height: 100%; color: var(--content-primary); }
h3, button { display: flex; align-items: center; gap: 8px; }
nav { flex: 1; min-height: 0; padding: 0 7px 12px; overflow: auto; }
h3 { margin: 14px 2px 7px; gap: 4px; white-space: nowrap; font-size: clamp(12px, .78rem, 16px); line-height: 26px; color: var(--content-secondary); }
p { font-size: 0.75rem; line-height: 1.5; color: var(--content-muted); margin: 4px 10px 16px; overflow-wrap: anywhere; }
button { color: inherit; background: transparent; border: none; font: inherit; font-size: 0.8rem; padding: 7px 9px; border-radius: var(--radius-sm); cursor: pointer; }
h3 button { font-size: clamp(11px, .7rem, 14px); margin-left: auto; padding: 0 2px; color: var(--accent); }
.folder-menu button { width: 100%; }
button:hover { background: var(--surface-hover); }
.folder-menu { position: fixed; z-index: 1500; padding: 5px; border: 1px solid var(--line-default); border-radius: var(--radius-md); background: var(--surface-raised); color: var(--content-primary); box-shadow: var(--shadow-popover); max-height: calc(100vh - 16px); overflow: auto; }
</style>
