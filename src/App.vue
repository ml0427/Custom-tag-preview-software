<script setup lang="ts">
import { computed, nextTick, ref, onMounted, onUnmounted } from 'vue'
import { api, type Source, type Tag } from './api'
import type { SourceStatus } from './composables/useSources'
import { emptyFilter, retainTags, singleTag } from './utils/galleryFilters'
import { useToast } from './composables/useToast'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { useItemTypes } from './composables/useItemTypes'
import { useRandomFolderReturn } from './composables/useRandomOpen'
import ActivityBar from './components/ActivityBar.vue'
import TagSidebar from './components/TagSidebar.vue'
import SourcePanel from './components/SourcePanel.vue'
import ItemGallery from './components/ItemGallery.vue'
import FileHealthView from './components/FileHealthView.vue'
import SettingsPanel from './components/SettingsPanel.vue'
import ToastContainer from './components/ToastContainer.vue'
import AppUpdateDialog from './components/AppUpdateDialog.vue'
import { useAppUpdater } from './composables/useAppUpdater'

const appUpdater = useAppUpdater()
let updateCheckTimer: ReturnType<typeof setTimeout> | null = null

onMounted(() => {
  void appUpdater.initialize()
  updateCheckTimer = setTimeout(() => { void appUpdater.checkForUpdates(false) }, 5000)
})

const activePanel = ref<string | null>(null)
const tagFilter = ref(emptyFilter())
const tagsVisited = ref(false)
const sourcePanel = ref<InstanceType<typeof SourcePanel> | null>(null)
const tagSidebar = ref<InstanceType<typeof TagSidebar> | null>(null)
const selectedSourcePath = ref<string | null>(null)
const { navigateDirectory, returningFolder } = useRandomFolderReturn(selectedSourcePath)
const allTags = ref<Tag[]>([])
const workspaceGalleryRef = ref<InstanceType<typeof ItemGallery> | null>(null)
const tagGalleryRef = ref<InstanceType<typeof ItemGallery> | null>(null)
const lastMainView = ref<'workspace' | 'tags'>('workspace')
const visibleGallery = computed(() => activePanel.value ?? lastMainView.value)
const settingsRuleName = ref('comic')
const { show: showToast } = useToast()

const openSidebar = (view: 'tags' | 'workspace') => {
  if (view === 'tags') tagsVisited.value = true
  lastMainView.value = view
  activePanel.value = view
}

const handleActivitySelect = (id: string) => {
  if (activePanel.value === id) activePanel.value = null
  else if (id === 'workspace' || id === 'tags') openSidebar(id)
  else activePanel.value = id
}

const dismissNarrowSidebar = () => {
  if (window.innerWidth < 960 && (activePanel.value === 'tags' || activePanel.value === 'workspace')) {
    activePanel.value = null
  }
}

const addFirstSource = async () => {
  openSidebar('workspace')
  await nextTick()
  await sourcePanel.value?.handleAddSource()
}

const handleJumpToTag = async (tagId: number) => {
  tagFilter.value = singleTag(tagId)
  openSidebar('tags')
  await nextTick()
  tagGalleryRef.value?.clearSearch()
}

const handleEditRules = (ruleName?: string) => {
  if (ruleName) settingsRuleName.value = ruleName
  activePanel.value = 'settings'
}

const handleGalleryItemUpdated = () => {
  workspaceGalleryRef.value?.refresh()
  tagGalleryRef.value?.refresh()
}

const loadGlobalTags = async () => {
  allTags.value = await api.getTags()
}

// The gallery and the collapsible sidebar share one source list. Reopening
// the panel must not reload all sources or briefly suggest an empty library.
const sourceList = ref<Source[]>([])
const sourceStatus = ref<SourceStatus>('loading')
let sourceRequest = 0
const loadInitialSource = async () => {
  const request = ++sourceRequest
  sourceStatus.value = 'loading'
  try {
    const sources = await api.getSources()
    if (request !== sourceRequest) return
    sourceList.value = sources
    if (selectedSourcePath.value === null && sources.length > 0) {
      selectedSourcePath.value = sources[0].path
    }
    sourceStatus.value = 'ready'
  } catch (error) {
    if (request !== sourceRequest) return
    sourceStatus.value = 'error'
    showToast('讀取工作目錄失敗：' + String(error), 'error')
  }
}

const handleSidebarChanged = (tags: Tag[]) => {
  allTags.value = tags
  tagFilter.value = retainTags(tagFilter.value, tags)
  handleGalleryItemUpdated()
}

const handleTagsChanged = async () => {
  await loadGlobalTags()
  tagFilter.value = retainTags(tagFilter.value, allTags.value)
  await tagSidebar.value?.loadTags()
}

const { load: loadItemTypes } = useItemTypes()

// ── Scan progress bar ─────────────────────────────────────────────────────────
const scanProgress = ref<{ active: boolean; current: number; name: string }>({
  active: false, current: 0, name: ''
})
const isScanCancelling = ref(false)
const scanStatusText = computed(() => (
  isScanCancelling.value ? '取消中...' : `掃描中... ${scanProgress.value.current} 個項目`
))
let scanHideTimer: ReturnType<typeof setTimeout> | null = null
let unlistenScan: UnlistenFn | null = null

const resetScanHideTimer = () => {
  if (scanHideTimer) clearTimeout(scanHideTimer)
  scanHideTimer = setTimeout(() => {
    scanProgress.value.active = false
    isScanCancelling.value = false
  }, 1500)
}

const handleCancelScan = async () => {
  if (isScanCancelling.value) return
  isScanCancelling.value = true
  try {
    await api.cancelScan()
    scanProgress.value = {
      active: true,
      current: scanProgress.value.current,
      name: '正在取消掃描...',
    }
    showToast('已送出取消掃描', 'info')
  } catch (e) {
    console.error('handleCancelScan: failed to cancel scan', e)
    isScanCancelling.value = false
    showToast('取消掃描失敗', 'error')
  }
}

onMounted(async () => {
  loadGlobalTags()
  loadItemTypes()
  loadInitialSource()
  unlistenScan = await listen<{ current: number; name: string; cancelled?: boolean }>('scan-progress', ({ payload }) => {
    scanProgress.value = { active: true, current: payload.current, name: payload.name }
    if (payload.cancelled) {
      isScanCancelling.value = false
      showToast('掃描已取消', 'info')
    }
    resetScanHideTimer()
  })
})

onUnmounted(() => {
  if (updateCheckTimer) clearTimeout(updateCheckTimer)
  unlistenScan?.()
  if (scanHideTimer) clearTimeout(scanHideTimer)
})
</script>

<template>
  <div class="app-shell" @contextmenu.prevent>
    <ActivityBar :active="activePanel" @select="handleActivitySelect" />

    <transition name="panel-slide">
      <aside v-if="activePanel && activePanel !== 'file-health' && activePanel !== 'settings'" class="context-sidebar">
        <TagSidebar
          v-if="activePanel === 'tags'"
          ref="tagSidebar"
          v-model:filter="tagFilter"
          @changed="handleSidebarChanged"
        />
        <SourcePanel
          v-else-if="activePanel === 'workspace'"
          ref="sourcePanel"
          :selectedPath="selectedSourcePath"
          :sources="sourceList"
          :sourceStatus="sourceStatus"
          @retrySources="loadInitialSource"
          @select="(path) => { selectedSourcePath = path; }"
          @sourcesChanged="loadInitialSource(); loadGlobalTags(); tagGalleryRef?.refresh()"
          @folderCreated="() => { workspaceGalleryRef?.refresh(); tagGalleryRef?.refresh(); loadGlobalTags(); }"
          @editRules="handleEditRules"
        />
      </aside>
    </transition>

    <main class="content-stage" @pointerdown="dismissNarrowSidebar">
      <FileHealthView v-if="activePanel === 'file-health'" :sourcePath="selectedSourcePath" />
      <SettingsPanel
        v-else-if="activePanel === 'settings'"
        :initialRuleName="settingsRuleName"
        @ruleSelected="settingsRuleName = $event"
        @categorySaved="loadItemTypes()"
        @tagsChanged="handleTagsChanged"
      />
      <template v-else>
        <ItemGallery
          v-show="visibleGallery === 'workspace'"
          :active="visibleGallery === 'workspace'"
          ref="workspaceGalleryRef"
          viewStateKey="workspace"
          :sourceStatus="sourceStatus"
          @retrySources="loadInitialSource"
          @addSource="addFirstSource"
          :sourcePath="selectedSourcePath"
          :returningFolder="returningFolder"
          :allTags="allTags"
          @itemUpdated="handleGalleryItemUpdated"
          @itemDeleted="handleGalleryItemUpdated"
          @tagsChanged="handleTagsChanged"
          @navigateDir="navigateDirectory"
          @jumpToTag="handleJumpToTag"
          @openFileHealth="activePanel = 'file-health'"
          @editRules="handleEditRules"
        />
        <ItemGallery
          v-if="tagsVisited"
          v-show="visibleGallery === 'tags'"
          :active="visibleGallery === 'tags'"
          ref="tagGalleryRef"
          viewStateKey="tags"
          :sourcePath="null"
          v-model:tagFilter="tagFilter"
          @addSource="addFirstSource"
          @openTags="openSidebar('tags')"
          :allTags="allTags"
          @itemUpdated="handleGalleryItemUpdated"
          @itemDeleted="handleGalleryItemUpdated"
          @tagsChanged="handleTagsChanged"
          @navigateDir="(path, random) => { navigateDirectory(path, random); openSidebar('workspace'); }"
          @jumpToTag="handleJumpToTag"
          @openFileHealth="activePanel = 'file-health'"
          @editRules="handleEditRules"
        />
      </template>
    </main>

    <ToastContainer />
    <AppUpdateDialog />

    <!-- 掃描進度條 -->
    <Teleport to="body">
      <transition name="scan-bar">
        <div v-if="scanProgress.active" class="scan-status-capsule">
          <span class="scan-spinner"></span>
          <span class="scan-text">{{ scanStatusText }}</span>
          <span class="scan-name">{{ scanProgress.name }}</span>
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
.app-shell {
  display: flex;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  background: var(--surface-canvas);
}

.context-sidebar {
  width: 232px;
  height: 100vh;
  flex: 0 0 auto;
  background: var(--surface-panel);
  border-right: 1px solid var(--line-default);
  overflow: hidden;
}

.content-stage {
  min-width: 0;
  flex: 1 1 auto;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--surface-canvas);
}

.panel-slide-enter-active,
.panel-slide-leave-active {
  transition: width var(--transition-base), opacity var(--transition-base);
  overflow: hidden;
}

.panel-slide-enter-from,
.panel-slide-leave-to {
  width: 0;
  opacity: 0;
}

.panel-slide-enter-to,
.panel-slide-leave-from {
  width: 232px;
  opacity: 1;
}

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

@media (max-width: 1279px) {
  .context-sidebar { width: 228px; }
}

@media (max-width: 959px) {
  .context-sidebar {
    position: fixed;
    top: 0;
    bottom: 0;
    left: 60px;
    z-index: 300;
    width: min(260px, calc(100vw - 60px));
    box-shadow: var(--shadow-modal);
  }
}
</style>
