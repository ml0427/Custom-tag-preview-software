import { createApp } from 'vue'
import { createPinia } from 'pinia'
import './style.css'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import App from './App.vue'
import SettingsWindow from './SettingsWindow.vue'
import { api } from './api'
import { hasLegacyPreferences, migrateTagPreferences } from './utils/tagPreferences'
import { useToast } from './composables/useToast'
import { useThemeStore } from './stores/themeStore'
import { useFontSizeStore } from './stores/fontSizeStore'
import { installTextCopy } from './utils/textCopy'

const settingsOnly = isTauri() && getCurrentWindow().label === 'settings'
const app = createApp(settingsOnly ? SettingsWindow : App)
app.use(createPinia())

useThemeStore().init()
useFontSizeStore().init()
installTextCopy()

async function start() {
  try {
    if (!settingsOnly && hasLegacyPreferences(localStorage)) {
      const mapping = await api.legacyTagMap()
      if (Object.keys(mapping).length) {
        const unresolved = migrateTagPreferences(localStorage, mapping, await api.getTags())
        if (unresolved) useToast().show('部分舊標籤偏好尚未對應，已保留原設定。', 'info', 6000)
      }
    }
  } catch (error) {
    useToast().show('未能轉換舊標籤偏好：' + String(error), 'error')
  }
  app.mount('#app')
}
void start()
