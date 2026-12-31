<script setup lang="ts">
import { provideTagVisibility } from '../composables/useTagVisibility'
import { computed, ref, onMounted, onBeforeUnmount, watch } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import type { Tag } from '../api'
import { useToast } from '../composables/useToast'
import { useRandomFolderReturn } from '../composables/useRandomOpen'
import { revision } from '../composables/useExplorer'
import { isFileDrag, fileAction } from '../composables/useFileOperations'
import { dropTags, hasTagDrag } from '../tagGroups'
import { retainTags, singleTag, type GalleryFilter, type TagFilter } from '../utils/galleryFilters'
import { locationFor, navigate, parentOf, saveView, travel, type ExplorerTab, type Panel } from '../utils/explorer'
import { pathKey } from '../utils/pathKey'
import ItemGallery from './ItemGallery.vue'
import ThemeMenu from './ThemeMenu.vue'
import TagSidebar from './TagSidebar.vue'
import SourcePanel from './SourcePanel.vue'
import HomeView from './HomeView.vue'
import AddressBar from './AddressBar.vue'
import GalleryToolbar from './GalleryToolbar.vue'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ tab: ExplorerTab; active: boolean; drives: string[]; driveError: string; allTags: Tag[] }>()
const emit = defineEmits<{
  (e:'openTab', path: string | null, filter?: GalleryFilter): void
  (e:'openWindow' | 'edit' | 'rules' | 'changes', path: string): void
  (e:'rebuild', path?: string): void
  (e:'editRules', ruleName?: string): void
  (e:'settings' | 'updated' | 'tagsChanged' | 'directoryLoaded' | 'refreshDrives'): void
}>()
const { show } = useToast()
const tab = props.tab
const gallery = ref<InstanceType<typeof ItemGallery>>()
const results = ref<InstanceType<typeof ItemGallery>>()
const tagSidebar = ref<InstanceType<typeof TagSidebar>>()
const address = ref<InstanceType<typeof AddressBar>>()
const temporarily = ref<Panel>()
const panel = computed(() => temporarily.value ?? tab.mode)
const preview = ref<ReturnType<typeof locationFor>>()
const directory = computed(() => preview.value ?? tab.workspace.current)
const history = computed(() => panel.value === 'workspace' && preview.value
  ? { ...tab.workspace, current: preview.value } : tab[panel.value])
const current = computed(() => history.value.current)
const filter = computed(() => tab.tags.current)
const home = computed(() => panel.value === 'workspace' && !directory.value.path)
const viewer = computed(() => panel.value === 'tags' ? results.value : gallery.value)
const narrow = ref(false)
const homeRevision = ref(0)
const treeRevision = ref(0)
function reload() {
  treeRevision.value++
  refresh()
  emit('refreshDrives')
}
let hover = 0
const switchPanel = (mode: Panel) => {
  temporarily.value = undefined
  if (mode === 'tags') tab.visited = true
  tab.mode = mode
}
function hoverPanel(event: DragEvent, mode: Panel) {
  if (!isFileDrag(event) && !hasTagDrag(event)) return
  cancelHover()
  hover = window.setTimeout(() => {
    temporarily.value = mode
    if (mode === 'tags') tab.visited = true
    narrow.value = true
  }, 350)
}
const cancelHover = () => window.clearTimeout(hover)
let folderTimer = 0
let pendingFolder = ''
function cancelFolder() {
  window.clearTimeout(folderTimer)
  pendingFolder = ''
}
function folderTarget(event: DragEvent) {
  return event.target instanceof Element
    ? event.target.closest<HTMLElement>('.sidebar-content [data-ctp-dest], .tile[data-ctp-dest]')?.dataset.ctpDest
    : undefined
}
function hoverFolder(event: DragEvent) {
  if (!hasTagDrag(event) || panel.value !== 'workspace') return
  const path = folderTarget(event)
  if (!path) return cancelFolder()
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy'
  if (path === pendingFolder) return
  cancelFolder()
  pendingFolder = path
  folderTimer = window.setTimeout(() => {
    const original = tab.workspace.current.path
    preview.value = original && pathKey(original) === pathKey(path) ? undefined : locationFor(path)
  }, 600)
}
function endDrag(event?: DragEvent) {
  cancelHover()
  cancelFolder()
  if (props.active && event?.type === 'drop' && hasTagDrag(event) && panel.value === 'workspace') {
    const path = folderTarget(event)
    if (path) {
      void dropTags(event, [path]).then(changed => { if (changed) emit('updated') })
    } else if (event.target instanceof Element && event.target.closest('.table-wrapper [data-ctp-path]')) {
      // Keep the target visible while its drop handler applies the tags.
      if (preview.value) navigate(tab.workspace, preview.value)
      tab.mode = 'workspace'
    }
  }
  preview.value = undefined
  if (temporarily.value) narrow.value = false
  temporarily.value = undefined
}
const leaveWindow = (e: DragEvent) => {
  if (!e.relatedTarget && (e.clientX <= 0 || e.clientY <= 0 || e.clientX >= innerWidth || e.clientY >= innerHeight)) endDrag()
}
onMounted(() => {
  window.addEventListener('dragend', endDrag, true)
  window.addEventListener('drop', endDrag, true)
  window.addEventListener('dragleave', leaveWindow)
})
onBeforeUnmount(() => {
  endDrag()
  window.removeEventListener('dragend', endDrag, true)
  window.removeEventListener('drop', endDrag, true)
  window.removeEventListener('dragleave', leaveWindow)
})
const source = computed({
  get: () => directory.value.path,
  set: path => navigate(tab.workspace, locationFor(path)),
})
const { navigateDirectory, returningFolder } = useRandomFolderReturn(source)
function openPath(path: string | null, random = false) {
  switchPanel('workspace')
  narrow.value = false
  if (path && /(^|[\\/])\.ctp([\\/]|$)/i.test(path)) return show('無法開啟內部資料夾', 'error')
  if (path === source.value && !directory.value.search) return
  if (path) navigateDirectory(path, random)
  else source.value = null
}
async function choose() {
  try {
    const path = await open({ directory: true, multiple: false, title: '開啟資料夾' })
    if (path) openPath(path)
  } catch (e) { show('無法開啟資料夾：' + String(e), 'error') }
}
function go(to: 'back' | 'forward' | 'up') {
  if (to === 'up') {
    if (tab.mode === 'workspace' && source.value) openPath(parentOf(source.value))
  } else travel(history.value, to)
}
const tagQuery = (id: number) => ({ tags: singleTag(id), search: '', frequent: false })
function applySaved(next: GalleryFilter) {
  switchPanel('tags')
  navigate(tab.tags, { ...locationFor(null, next), view: { ...filter.value.view, widths: { ...filter.value.view.widths }, columns: [...filter.value.view.columns] } })
  narrow.value = false
}
function replaceTags(tags: TagFilter) {
  applySaved({ tags, search: filter.value.search, frequent: filter.value.frequent })
}
const openTagTab = (id: number) => emit('openTab', null, tagQuery(id))
function refresh(paths: string[] = []) {
  if (!paths.length || paths.some(p => source.value && pathKey(p) === pathKey(source.value))) {
    if (source.value) void gallery.value?.refresh()
    else homeRevision.value++
  }
  if (!paths.length || tab.mode === 'tags') refreshResults()
}
const refreshResults = () => { if (tab.visited) void results.value?.refresh() }
function refreshTags() {
  filter.value.tags = retainTags(filter.value.tags, props.allTags)
  void tagSidebar.value?.loadTags()
}
function command(action: string) {
  if (home.value && !['settings','choose','rebuild','undo','redo'].includes(action)) return
  if (action === 'settings') {
    narrow.value = false
    return emit('settings')
  }
  if (action === 'choose') return choose()
  if (action === 'rebuild') return emit('rebuild')
  if (action === 'children' && source.value) {
    saveView(source.value, directory.value.view, true)
    return show('已套用至子目錄，個別檢視設定會保留。', 'success')
  }
  if (['undo','redo'].includes(action)) return fileAction(action, [], null)
  return viewer.value?.command(action)
}
provideTagVisibility(()=>panel.value==='tags'?null:source.value)
const editPath = () => address.value?.edit()
watch(() => props.active, active => { if (!active) endDrag() })
defineExpose({ reload, refresh, refreshTags, refreshResults, command, editPath, go })
</script>

<template>
  <section class="explorer-pane" @dragover.capture="hoverFolder">
    <AddressBar ref="address" :history="history" :tags="panel === 'tags'" :drives="drives"
      @go="go" @navigate="openPath" @refresh="reload" @menu="narrow = !narrow"/>
    <GalleryToolbar :state="current" :home="home" :frequentMode="current.frequent"
      :canBatch="!home && !!viewer?.canBatch"
      @update:frequentMode="current.frequent = $event" @command="command"/>
    <div class="panels">
      <aside class="context-sidebar" :class="{ expanded: narrow }">
        <nav aria-label="主要導覽">
          <button :aria-pressed="panel === 'workspace'" @click="switchPanel('workspace')"
            @dragenter="hoverPanel($event, 'workspace')" @dragover.prevent @dragleave="cancelHover">
            <AppIcon name="folder" :size="16"/>目錄
            <AppIcon v-if="panel === 'workspace'" class="selected-mark" name="check" :size="15" aria-hidden="true"/>
          </button>
          <button :aria-pressed="panel === 'tags'" @click="switchPanel('tags')"
            @dragenter="hoverPanel($event, 'tags')" @dragover.prevent @dragleave="cancelHover">
            <AppIcon name="tag" :size="16"/>標籤
            <AppIcon v-if="panel === 'tags'" class="selected-mark" name="check" :size="15" aria-hidden="true"/>
          </button>
        </nav>
        <div v-show="panel === 'workspace'" class="sidebar-content">
          <SourcePanel :key="revision + '-' + treeRevision" :selectedPath="directory.path" :drives="drives" :driveError="driveError"
            @select="openPath" @edit="emit('edit',$event)"
            @rules="emit('rules',$event)" @rebuild="emit('rebuild',$event)"
            @openTab="emit('openTab',$event)" @openWindow="emit('openWindow',$event)"/>
        </div>
        <div v-if="tab.visited" v-show="panel === 'tags'" class="sidebar-content">
          <TagSidebar ref="tagSidebar" :filter="filter.tags" :current="filter"
            @update:filter="replaceTags" @openTab="openTagTab" @applySaved="applySaved" @editRules="emit('editRules')" @changed="emit('updated')" />
        </div>
        <div class="settings-footer">
          <ThemeMenu :active="active" />
          <button type="button" class="open-settings" title="設定" @click="command('settings')">
            <AppIcon name="settings" :size="17"/>設定
          </button>
        </div>
      </aside>
      <main class="content-stage" @pointerdown="narrow = false">
        <HomeView v-if="home || (tab.mode === 'workspace' && !tab.workspace.current.path)" v-show="home" :key="homeRevision" :tags="allTags" :drives="drives"
          @select="openPath" @openTab="emit('openTab',$event)" @tagTab="openTagTab" @filter="applySaved" />
        <ItemGallery v-for="mode in (['workspace','tags'] as const)" :key="mode"
          :ref="el => { if (mode === 'workspace') gallery = el as InstanceType<typeof ItemGallery>; else results = el as InstanceType<typeof ItemGallery> }"
          v-show="panel === mode && !home" :active="active && panel === mode && !home"
          :state="mode === 'workspace' ? directory : filter" :sourcePath="mode === 'workspace' ? directory.path : null"
          :returningFolder="mode === 'workspace' ? returningFolder : null"
          :tagFilter="mode === 'tags' && tab.visited ? filter.tags : undefined"
          :allTags="allTags" @chooseFolder="choose" @openTags="switchPanel('tags')"
          @update:tagFilter="replaceTags" @itemUpdated="emit('updated')" @itemDeleted="emit('updated')"
          @tagsChanged="emit('tagsChanged')" @navigateDir="openPath" @jumpToTag="applySaved(tagQuery($event))"
          @showChanges="emit('changes', $event)" @directoryLoaded="emit('directoryLoaded')"
          @folderRules="emit('rules',$event)" @rebuild="emit('rebuild',$event)" @editRules="emit('editRules',$event)"
          @openTab="emit('openTab',$event)" @openWindow="emit('openWindow',$event)" />
      </main>
    </div>
  </section>
</template>

<style scoped>
.explorer-pane, .content-stage, .context-sidebar { display: flex; flex-direction: column; min-height: 0; min-width: 0; }
.explorer-pane, .content-stage, .panels, .sidebar-content { flex: 1; }
.panels { display: flex; min-height: 0; }
.context-sidebar { position: absolute; inset: 0 auto 0 0; width: var(--sidebar-width); border-right: 1px solid var(--line-default); background: var(--surface-canvas); }
.sidebar-content { min-height: 0; overflow: hidden; }
.settings-footer { display: flex; align-items: stretch; gap: 5px; flex: none; border-top: 1px solid var(--line-default); padding: 6px 7px; }
.open-settings { flex: 1; display: flex; justify-content: center; align-items: center; gap: 9px; padding: 8px 4px; background: transparent; color: var(--content-primary); border-radius: 5px; font-size: var(--sidebar-action-font-size); }
.open-settings:hover { background: var(--surface-hover); }
.open-settings:focus-visible { outline: 2px solid var(--accent); }
nav { display: flex; gap: 5px; padding: 5px 7px; min-height: 40px; }
nav button { position: relative; flex: 1; white-space: nowrap; background: transparent; color: inherit; display: flex; gap: 7px; padding: 7px; font-size: clamp(12px, .9rem, 18px); justify-content: center; align-items: center; border-radius: 5px; }
nav button :deep(svg) { pointer-events: none; }
@media (max-width: 1150px) {
  nav button { gap: 4px; padding-inline: 3px 12px; }
}
nav button[aria-pressed="false"] { color: var(--content-secondary); }
nav button[aria-pressed="false"]:hover { background: var(--surface-hover); color: var(--content-primary); }
nav button[aria-pressed="true"] { background: var(--accent); color: var(--text-on-accent); font-weight: 700; }
nav button .selected-mark { position: absolute; right: clamp(4px, 1.1vw - 7px, 9px); stroke-width: 2.5; }
nav button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
@media (max-width: 700px) {
  .context-sidebar { z-index: 320; width: min(280px,85vw); box-shadow: var(--shadow-modal); }
  .context-sidebar:not(.expanded) { display: none; }
}
</style>
