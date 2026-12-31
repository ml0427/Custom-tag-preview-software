<script setup lang="ts">
import { computed, ref, onMounted, onUnmounted, watch, watchEffect } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { api, type Item, type IndexStatus, type IndexProgress, type Tag } from './api'
import { fileAction, isFileDrag, dropFiles, setSelectionProvider } from './composables/useFileOperations'
import { onChange, openSettings } from './platform'
import { revision } from './composables/useExplorer'
import { provideTagSyncStatus } from './composables/useTagSyncStatus'
import { useWindows } from './composables/useWindows'
import { filterIds, type GalleryFilter } from './utils/galleryFilters'
import { label, makeTab, type ExplorerTab } from './utils/explorer'
import TransferDialog from './components/TransferDialog.vue'
import AppIcon from './components/AppIcon.vue'
import ExplorerPane from './components/ExplorerPane.vue'
import { useToast } from './composables/useToast'
import { emit as broadcast, listen, type UnlistenFn } from '@tauri-apps/api/event'
import { useItemTypes } from './composables/useItemTypes'
import ExternalChangesDialog from './components/ExternalChangesDialog.vue'
import RuleManager from './components/RuleManager.vue'
import RebuildDialog from './components/RebuildDialog.vue'
import LegacyCleanupDialog, { type LegacyCleanupStatus } from './components/LegacyCleanupDialog.vue'
import { manualPaths } from './components/scanPlan'
import FileMenu from './components/FileMenu.vue'
import ScanWizardModal from './components/ScanWizardModal.vue'
import FolderDetailModal from './components/FolderDetailModal.vue'
import ToastContainer from './components/ToastContainer.vue'
import AppUpdateDialog from './components/AppUpdateDialog.vue'
import { useAppUpdater } from './composables/useAppUpdater'

provideTagSyncStatus()
const appUpdater = useAppUpdater()
let updateCheckTimer: ReturnType<typeof setTimeout> | null = null

const { tabs, current, active, start, spawn, move, close, add } = useWindows()
const allTags = ref<Tag[]>([])
const { show: showToast, confirmState } = useToast()
const pages = new Map<string, InstanceType<typeof ExplorerPane>>()
const focused = () => active.value && pages.get(active.value.id)
setSelectionProvider(() => active.value ? active.value[active.value.mode].current.selected : [])
const openTab = (path: string | null = null, filter?: GalleryFilter) => {
  add(makeTab(path, filter))
}
const ruleEditor = ref<{ name?: string }>()
const handleEditRules = (name?: string) => { ruleEditor.value = { name } }
const showSettings = () => {
  void openSettings().catch(error => showToast('無法開啟設定：' + String(error), 'error'))
}
const title = (tab: ExplorerTab) => {
  if (tab.mode === 'workspace') return tab.workspace.current.path ? label(tab.workspace.current.path) : '首頁'
  const ids = filterIds(tab.tags.current.tags)
  const name = allTags.value.find(tag => tag.id === ids[0])?.name
  return ids.length === 1 && name ? '標籤 · ' + name : ids.length ? '標籤 · ' + ids.length + ' 個條件' : '所有標籤'
}
const activate = (index: number) => {
  current.value = index
}
let hover = 0
const cancelHover = () => window.clearTimeout(hover)
const tabMenu = ref<ExplorerTab | null>(null)
const register = (id: string, el: unknown) => {
  if (el) pages.set(id, el as InstanceType<typeof ExplorerPane>)
  else pages.delete(id)
}
let dragging: ExplorerTab | null = null
const beginTab = (event: DragEvent, tab: ExplorerTab) => {
  dragging = tab
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = 'move'
    event.dataTransfer.setData('application/x-ctp-tab', tab.id)
  }
}
const endTab = (e: DragEvent) => {
  const source = dragging
  dragging = null
  if (source && (e.clientX < 0 || e.clientY < 0 || e.clientX >= innerWidth || e.clientY >= innerHeight))
    void spawn(source, true)
}
const hoverTab = (e: DragEvent, index: number) => {
  window.clearTimeout(hover)
  if (isFileDrag(e) || e.dataTransfer?.types.includes('application/x-ctp-tags'))
    hover = window.setTimeout(() => activate(index), 550)
}
const dropTab = (e: DragEvent, index: number) => {
  window.clearTimeout(hover)
  if (dragging) {
    move(dragging.id, index)
    dragging = null
  } else {
    const tab = tabs.value[index]
    const path = tab.workspace.current.path
    if (tab.mode === 'workspace' && path && isFileDrag(e)) void dropFiles(e, path)
  }
}
const onKey = (e: KeyboardEvent) => {
  if (e.defaultPrevented || !active.value || e.isComposing) return
  const key = e.key.toLowerCase()
  // Let WebView2 copy selected text before dispatching file shortcuts.
  if (e.ctrlKey && key === 'c' && window.getSelection()?.toString()) return
  const target = e.target as HTMLElement
  if (target.closest('[role="dialog"],.modal-overlay,.workbench-modal') ||
    document.querySelector('[aria-modal="true"],.reader-shell,.confirm-overlay,.workbench-modal')) return
  if (e.ctrlKey && e.shiftKey && key === 'n') void focused()?.command('newFolder')
  else if (e.ctrlKey && key === 'n') void spawn(active.value)
  else if (e.ctrlKey && key === 't') openTab()
  else if (e.ctrlKey && key === 'w') void close(current.value)
  else if (e.ctrlKey && key === 'tab') activate((current.value + tabs.value.length + (e.shiftKey ? -1 : 1)) % tabs.value.length)
  else if (e.ctrlKey && key === 'l') focused()?.editPath()
  else if (target.closest('input,textarea,select,[contenteditable="true"]')) return
  else if (e.altKey && key === 'arrowleft') focused()?.go('back')
  else if (e.altKey && key === 'arrowright') focused()?.go('forward')
  else if (e.altKey && key === 'arrowup') focused()?.go('up')
  else if (key === 'f5' || (e.ctrlKey && key === 'r')) focused()?.reload()
  else if (e.ctrlKey && (key === 'z' || key === 'y')) void fileAction(key === 'z' ? 'undo' : 'redo', [], null)
  else if (target.closest('.context-sidebar')) return
  else {
    const action = (e.ctrlKey ? ({ a: 'all', x: 'cut', c: 'copy', v: 'paste', n: 'newFolder' } as Record<string, string>)[key]
      : key === 'f2' ? 'rename' : key === 'delete' ? 'trash' : undefined)
    if (!action || e.repeat) return
    void focused()?.command(action)
  }
  e.preventDefault()
}
const mouseHistory = (e: MouseEvent) => {
  if (![3,4].includes(e.button)) return
  if (cleanupOpen.value) return e.preventDefault()
  e.preventDefault()
  if (e.type === 'mouseup') focused()?.go(e.button === 3 ? 'back' : 'forward')
}
let stopChanges: (() => void) | undefined
let stopRules: UnlistenFn | undefined
const handleGalleryItemUpdated = (paths: string[] = []) => {
  pages.forEach(page => page.refresh(paths))
}
watch(revision, () => handleGalleryItemUpdated())
let tagRequest = 0
const loadGlobalTags = async () => {
  const current = ++tagRequest
  try {
    const tags = await api.getTags()
    if (tagRequest === current) allTags.value = tags
  } catch (error) {
    showToast('無法讀取標籤清單：' + String(error), 'error')
  }
}

const drives = ref<string[]>([])
const driveError = ref('')
const changesPath = ref<string | null>(null)
const rulesPath = ref<string | null>(null)
const editFolder = ref<Item | null>(null)
const loadDrives = async () => {
  try {
    drives.value = await api.listDrives()
    driveError.value = ''
  } catch (error) {
    drives.value = []
    driveError.value = '無法讀取磁碟：' + String(error)
  }
}
const editFolderDetails = async (path: string) => {
  try {
    const folder = await api.getItemByPath(path)
    if (!folder) throw new Error('資料夾不存在')
    editFolder.value = folder
  } catch (error) {
    showToast('無法讀取資料夾：' + String(error), 'error')
  }
}

const handleTagsChanged = async () => {
  await loadGlobalTags()
  pages.forEach(page => page.refreshTags())
}

const { load: loadItemTypes } = useItemTypes()

const reloadRules = async () => {
  try { await loadItemTypes(true) }
  catch (error) { showToast('無法重新載入規則：' + String(error), 'error') }
}
const notifyRules = () => {
  void broadcast('rules-changed').catch(error => {
    void reloadRules()
    showToast('無法通知其他視窗更新規則：' + String(error), 'error')
  })
}
const refreshViews = () => {
  handleGalleryItemUpdated()
  void handleTagsChanged()
}
const folderLoaded = () => {
  void checkIndex()
  // Browsing may discover a copied .ctp or apply rules to a new file.
  void handleTagsChanged()
  pages.forEach(page => page.refreshResults())
}

const indexStatus = ref<IndexStatus>('ok')
const showRebuild = ref(false)
const rebuildFolder = ref<string | null>(null)
const scanProgress = ref<IndexProgress | null>(null)
const isScanCancelling = ref(false)
const scanErrors = ref<string[]>([])
const scanStatusText = computed(() => isScanCancelling.value ? '正在取消…'
  : '正在重建索引 · ' + (scanProgress.value?.folders ?? 0) + ' 個資料夾')
let unlistenScan: UnlistenFn | null = null

const checkIndex = async () => {
  try {
    indexStatus.value = await api.indexStatus()
  } catch (error) {
    indexStatus.value = 'partial'
    showToast('無法確認搜尋索引：' + String(error), 'error')
  }
}
const offerRebuild = async (folder?: string) => {
  if (scanProgress.value) return showToast('標籤索引正在重建中')
  if (!folder) await loadDrives()
  rebuildFolder.value = folder ?? null
  showRebuild.value = true
}
const runRebuild = async (paths: string[], full: boolean) => {
  if (!paths.length || scanProgress.value) return
  showRebuild.value = false
  scanErrors.value = []
  scanProgress.value = { folders: 0, items: 0, errors: [], cancelled: false }
  try {
    const result = await api.rebuildIndex(paths, full)
    scanErrors.value = result.errors
    if (result.cancelled) showToast('已取消索引重建')
    else showToast('已檢查 ' + result.folders + ' 個資料夾，共 ' + result.items + ' 個項目', result.errors.length ? 'info' : 'success')
  } catch (error) {
    scanErrors.value = [String(error)]
  } finally {
    scanProgress.value = null
    isScanCancelling.value = false
    await checkIndex()
    // Rebuilding a search index must not trigger rules or regenerate thumbnails.
    await handleTagsChanged()
    pages.forEach(page => page.refreshResults())
  }
}
const handleCancelScan = async () => {
  if (isScanCancelling.value || !scanProgress.value) return
  isScanCancelling.value = true
  try {
    await api.cancelScan()
  } catch (error) {
    isScanCancelling.value = false
    showToast('無法取消：' + String(error), 'error')
  }
}

// Check for legacy files in parallel with the regular startup work. Only show
// one startup prompt at a time, and never unmount a decision while it is pending.
const startupReady = ref(false)
const cleanupOffer = ref<LegacyCleanupStatus | string | null>(null)
const cleanupOpen = ref(false)
const updateDue = ref(false)
const checkingUpdate = ref(false)

async function checkLegacyCleanup() {
  try {
    cleanupOffer.value = await invoke<LegacyCleanupStatus | null>('legacy_cleanup_status')
  } catch (error) {
    cleanupOffer.value = String(error)
  }
}

function closeLegacyCleanup() {
  cleanupOffer.value = null
  cleanupOpen.value = false
}

watchEffect(() => {
  if (!startupReady.value || cleanupOpen.value || showRebuild.value || scanProgress.value ||
      checkingUpdate.value || appUpdater.dialogVisible.value || confirmState.visible ||
      changesPath.value || editFolder.value || rulesPath.value || ruleEditor.value) return
  if (cleanupOffer.value !== null) {
    cleanupOpen.value = true
  } else if (updateDue.value) {
    updateDue.value = false
    checkingUpdate.value = true
    void appUpdater.checkForUpdates(false).finally(() => { checkingUpdate.value = false })
  }
})

onMounted(async () => {
  void loadGlobalTags()
  void loadItemTypes()
  window.addEventListener('keydown', onKey)
  window.addEventListener('mousedown', mouseHistory)
  window.addEventListener('mouseup', mouseHistory)
  try {
    if (await start()) {
      void appUpdater.initialize()
      void checkLegacyCleanup()
      updateCheckTimer = setTimeout(() => { updateDue.value = true }, 5000)
    }
    stopRules = await listen('rules-changed', reloadRules)
    stopChanges = await onChange(paths => { handleGalleryItemUpdated(paths); void handleTagsChanged() })
  } catch (error) {
    if (!tabs.value.length) openTab()
    showToast('視窗初始化失敗：' + String(error), 'error')
  }
  const ready = Promise.all([loadDrives(), checkIndex()])
  try {
    unlistenScan = await listen<IndexProgress>('index-progress', ({ payload }) => {
      if (scanProgress.value) scanProgress.value = payload
    })
  } catch (error) {
    showToast('無法接收索引進度：' + String(error), 'error')
  }
  await ready
  if (indexStatus.value === 'damaged' && !scanProgress.value) showRebuild.value = true
  startupReady.value = true
})

onUnmounted(() => {
  if (updateCheckTimer) clearTimeout(updateCheckTimer)
  stopChanges?.()
  stopRules?.()
  window.removeEventListener('keydown', onKey)
  window.removeEventListener('mousedown', mouseHistory)
  window.removeEventListener('mouseup', mouseHistory)
  unlistenScan?.()
})
</script>

<template>
  <div class="app-shell" :class="{ browsing: active }" @contextmenu.prevent>
    <header class="tab-band">
      <div class="tabs" role="tablist" aria-label="瀏覽分頁">
        <div v-for="(tab, i) in tabs" :key="tab.id" role="tab" :aria-selected="current === i"
          :title="tab.mode === 'workspace' && tab.workspace.current.path || title(tab)" tabindex="0"
          :data-ctp-path="tab.mode === 'workspace' && tab.workspace.current.path || undefined"
          :data-ctp-dest="tab.mode === 'workspace' && tab.workspace.current.path || undefined"
          draggable="true" @dragstart="beginTab($event, tab)" @dragend="endTab" @dragover.prevent
          @dragenter.self="hoverTab($event, i)" @dragleave.self="cancelHover()"
          @drop.prevent="dropTab($event, i)" @click="activate(i)" @keydown.enter="activate(i)"
          @auxclick.middle.prevent="close(i)" @contextmenu.prevent="tabMenu = tab">
          <AppIcon :name="tab.mode === 'tags' ? 'tag' : tab.workspace.current.path ? 'folder' : 'home'" :size="16" />
          <span>{{ title(tab) }}</span>
          <button aria-label="關閉分頁" @click.stop="close(i)"><AppIcon name="x" :size="14"/></button>
        </div>
      </div>
      <button class="new-tab" title="新增分頁 (Ctrl+T)" @click="openTab()">＋</button>
      <button v-if="tabMenu" class="detach" @click="spawn(tabMenu,true); tabMenu = null" @blur="tabMenu = null">移至新視窗</button>
    </header>
    <div v-if="indexStatus !== 'ok'" class="index-warning" role="status">
      標籤搜尋結果可能不完整。
      <button :disabled="!!scanProgress" @click="offerRebuild()">重建索引…</button>
    </div>
    <ExplorerPane v-for="(tab,i) in tabs" :key="tab.id" :ref="el => register(tab.id, el)"
      v-show="current === i" :active="current === i" :tab="tab"
      :allTags="allTags" :drives="drives" :driveError="driveError"
      @refreshDrives="loadDrives" @openTab="openTab" @openWindow="spawn(makeTab($event))"
      @rules="rulesPath = $event" @edit="editFolderDetails" @rebuild="offerRebuild"
      @changes="changesPath = $event" @settings="showSettings" @editRules="handleEditRules" @updated="refreshViews"
      @tagsChanged="handleTagsChanged" @directoryLoaded="folderLoaded" />
    <RuleManager v-if="ruleEditor" :initialRuleName="ruleEditor.name" @close="ruleEditor = undefined" @categorySaved="notifyRules" />
    <TransferDialog />
    <ToastContainer />
    <AppUpdateDialog />
    <LegacyCleanupDialog v-if="cleanupOpen && cleanupOffer !== null" :status="cleanupOffer" @close="closeLegacyCleanup" />

    <ExternalChangesDialog v-if="changesPath" :sourcePath="changesPath"
      @close="changesPath = null; refreshViews()" />
    <FolderDetailModal v-if="editFolder" :item="editFolder" :allTags="allTags"
      @close="editFolder = null" @updated="refreshViews" @deleted="editFolder = null; refreshViews()" />
    <FileMenu/>
    <ScanWizardModal v-if="manualPaths" path="" :paths="manualPaths" @applied="refreshViews" @close="manualPaths=null"/>
    <ScanWizardModal v-if="rulesPath" :path="rulesPath" @applied="refreshViews" @close="rulesPath = null" />
    <RebuildDialog v-if="showRebuild && !cleanupOpen" :status="indexStatus" :drives="drives" :folder="rebuildFolder"
      @start="runRebuild" @close="showRebuild = false" />
    <section v-if="scanErrors.length" class="scan-issues workbench-card" aria-live="polite">
      <button @click="scanErrors = []">關閉</button>
      <strong>索引重建有 {{ scanErrors.length }} 筆未完成</strong>
      <p v-for="(error, i) in scanErrors" :key="i">{{ error }}</p>
    </section>

    <Teleport to="body">
      <transition name="scan-bar">
        <div v-if="scanProgress" class="scan-status-capsule">
          <span class="scan-spinner"></span>
          <span class="scan-text">{{ scanStatusText }}</span>
          <span class="scan-name">{{ scanProgress.items }} 個項目</span>
          <button
            class="scan-cancel-btn"
            type="button"
            :disabled="isScanCancelling"
            @click="handleCancelScan"
            title="取消掃描"
          >
            {{ isScanCancelling ? '取消中' : '取消' }}
          </button>
        </div>
      </transition>
    </Teleport>
  </div>
</template>

<style scoped>
.app-shell { position: relative; --sidebar-width: clamp(195px, max(19vw, 10rem), 280px); display: flex; flex-direction: column; width: 100vw; height: 100vh; overflow: hidden; color: var(--content-primary); background: var(--surface-canvas); }
@media (min-width: 701px) {
  .app-shell.browsing { padding-inline-start: var(--sidebar-width); }
}
.tab-band, .tabs, [role="tab"], .tab-band button { display: flex; align-items: center; gap: 4px; }
.tab-band { padding: 5px 8px 0; background: var(--surface-panel); flex: none; }
.tabs { min-width: 0; overflow-x: auto; scrollbar-width: thin; }
[role="tab"] { flex: 0 1 216px; min-width: 104px; height: 35px; padding: 0 7px 0 12px; gap: 9px; cursor: default; border-radius: 8px 8px 0 0; font-size: clamp(12px, .8125rem, 19px); }
[role="tab"] span { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; pointer-events: none; }
[role="tab"] > :deep(svg) { color: var(--accent); pointer-events: none; }
.tab-band button { padding: 5px; color: inherit; background: transparent; border-radius: 4px; white-space: nowrap; }
[role="tab"][aria-selected="true"] { background: var(--surface-canvas); box-shadow: var(--shadow-sm); }
.tab-band .new-tab { font-size: 17px; }
.index-warning { padding: 8px 14px; background: var(--accent-bg-subtle); color: var(--content-primary); font-size: 0.8rem; }
.index-warning button, .scan-issues button { cursor: pointer; background: transparent; color: var(--accent); border: none; }
.scan-issues { position: fixed; right: 20px; bottom: 20px; z-index: 1100; width: min(500px, 80vw); max-height: 55vh; overflow: auto; padding: 15px; color: var(--content-primary); background: var(--surface-raised); box-shadow: var(--shadow-modal); border: 1px solid var(--line-default); border-radius: var(--radius-md); font-size: 0.82rem; overflow-wrap: anywhere; }
.scan-issues button { float: right; }
.scan-issues p { margin-top: 8px; white-space: pre-wrap; }

.scan-status-capsule {
  position: fixed;
  bottom: 20px;
  right: 24px;
  min-width: 280px;
  background: var(--surface-raised);
  border: 1px solid var(--line-default);
  border-left: 2px solid var(--catalog-spine);
  border-radius: var(--radius-lg);
  padding: 10px 12px;
  display: flex;
  align-items: center;
  gap: 10px;
  box-shadow: var(--shadow-popover);
  z-index: 1200;
  max-width: 420px;
  font-family: var(--font-mono);
}

.scan-spinner {
  width: 14px;
  height: 14px;
  border: 2px solid var(--border-default);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
  flex-shrink: 0;
}
@keyframes spin { to { transform: rotate(360deg); } }

.scan-text {
  font-size: 11px;
  color: var(--text-primary);
  white-space: nowrap;
  flex-shrink: 0;
  font-family: var(--font-mono);
}

.scan-name {
  font-size: 10px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
}

.scan-cancel-btn {
  flex-shrink: 0;
  min-width: 52px;
  height: 24px;
  padding: 0 10px;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-overlay-soft);
  color: var(--text-primary);
  font-size: 11px;
  font-family: var(--font-mono);
  cursor: pointer;
}

.scan-cancel-btn:disabled {
  opacity: 0.5;
  cursor: default;
}

.scan-cancel-btn:hover:not(:disabled) {
  border-color: var(--color-danger);
  color: var(--color-danger);
}

.scan-bar-enter-active, .scan-bar-leave-active { transition: opacity var(--transition-fast), transform var(--transition-fast); }
.scan-bar-enter-from, .scan-bar-leave-to { opacity: 0; transform: translateY(10px); }

.tab-band button:hover, [role="tab"]:hover { background: var(--surface-hover); }
</style>
