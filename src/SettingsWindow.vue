<script setup lang="ts">
import { onMounted, onBeforeUnmount } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import SettingsPanel from './components/SettingsPanel.vue'
import ToastContainer from './components/ToastContainer.vue'
import AppUpdateDialog from './components/AppUpdateDialog.vue'
import { useAppUpdater } from './composables/useAppUpdater'

const win = getCurrentWindow()
const updater = useAppUpdater()
function onKey(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing || document.querySelector('dialog[open],[aria-modal="true"],.confirm-overlay,.workbench-modal')) return
  if (event.key === 'Escape' && (event.target as HTMLElement).closest('input,textarea,select,[contenteditable]')) return
  if (event.key === 'Escape' || (event.ctrlKey && event.key.toLowerCase() === 'w')) {
    event.preventDefault()
    void win.close()
  }
}
onMounted(() => {
  document.title = '設定 · 檔案支配者'
  window.addEventListener('keydown', onKey)
  void updater.initialize()
})
onBeforeUnmount(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <div class="settings-window">
    <SettingsPanel />
    <ToastContainer />
    <AppUpdateDialog />
  </div>
</template>

<style scoped>
.settings-window { width: 100%; min-width: 0; height: 100vh; display: flex; flex-direction: column; overflow: hidden; }
</style>
