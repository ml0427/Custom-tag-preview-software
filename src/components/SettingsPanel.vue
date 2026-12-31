<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import { api } from '../api'
import { useAppUpdater } from '../composables/useAppUpdater'
import { preferences } from '../composables/useExplorer'
import { useToast } from '../composables/useToast'
import ContextMenuSettings from './ContextMenuSettings.vue'
import SettingsIcon from './SettingsIcon.vue'
import SettingsSwitch from './SettingsSwitch.vue'

const { show, confirm } = useToast()
const {
  currentVersion, availableVersion, autoCheck, status, statusText, errorMessage,
  busy: updating, setAutoCheck, checkForUpdates, showUpdate,
} = useAppUpdater()

const choosing = ref(false)
const startup = computed(() =>
  preferences.startup === 'folder' && !preferences.folder ? 'home' : preferences.startup)

async function chooseFolder() {
  if (choosing.value) return
  choosing.value = true
  try {
    const path = await open({
      title: '選擇啟動資料夾', directory: true, multiple: false,
      defaultPath: preferences.folder || undefined,
    })
    if (!path) return
    if (/(^|[\\/])\.ctp([\\/]|$)/i.test(path)) {
      show('請選擇 .ctp 以外的資料夾。', 'error')
      return
    }
    preferences.folder = path
    preferences.startup = 'folder'
  } catch (error) {
    show('無法選擇資料夾：' + String(error), 'error')
  } finally {
    choosing.value = false
  }
}

function changeStartup(event: Event) {
  const select = event.target as HTMLSelectElement
  if (select.value === 'folder' && !preferences.folder) {
    // Keep the original startup mode until a valid folder is returned.
    select.value = startup.value
    void chooseFolder()
  } else if (select.value === 'folder' || select.value === 'restore' || select.value === 'home') {
    preferences.startup = select.value
  }
}

const expanded = ref(false)
const diagnostics = ref<HTMLElement>()
const debugMode = ref<boolean>()
const debugLogPath = ref('')
const logBusy = ref(false)
const logError = ref('')

async function loadDiagnostics() {
  if (logBusy.value) return
  logBusy.value = true
  logError.value = ''
  try {
    const [enabled, path] = await Promise.all([api.getDebugMode(), api.getDebugLogPath()])
    debugMode.value = enabled
    debugLogPath.value = path
  } catch (error) {
    logError.value = '無法載入診斷設定：' + String(error)
  } finally {
    logBusy.value = false
  }
}
onMounted(loadDiagnostics)

async function toggleDiagnostics() {
  expanded.value = !expanded.value
  if (expanded.value) {
    await nextTick()
    diagnostics.value?.scrollIntoView({ block: 'nearest' })
  }
}

async function changeDebugMode(enabled: boolean) {
  if (logBusy.value || debugMode.value === undefined) return
  logBusy.value = true
  try {
    await api.setDebugMode(enabled)
    debugMode.value = enabled
  } catch (error) {
    show('無法變更除錯模式：' + String(error), 'error')
  } finally {
    logBusy.value = false
  }
}

async function logAction(action: 'open' | 'clear') {
  if (logBusy.value) return
  logBusy.value = true
  try {
    if (action === 'open') await api.openDebugLog()
    else if (await confirm('確定要清空診斷日誌嗎？此操作無法復原。', {
      confirmLabel: '清空', cancelLabel: '取消',
    })) {
      await api.clearDebugLog()
      show('已清空診斷日誌。', 'success')
    }
  } catch (error) {
    show((action === 'open' ? '開啟日誌失敗：' : '清空日誌失敗：') + String(error), 'error')
  } finally {
    logBusy.value = false
  }
}
</script>

<template>
  <div class="settings-scroll">
    <main>
      <h1>設定</h1>
      <section aria-labelledby="startup-heading">
        <h2 id="startup-heading">啟動與視窗</h2>
        <div class="row wide" :class="{ attached: startup === 'folder' }">
          <SettingsIcon name="home" />
          <div class="copy">
            <label for="startup" class="name">啟動時開啟</label>
            <span class="sub">選擇開啟檔案支配者時要顯示的內容</span>
          </div>
          <div class="select">
            <select id="startup" :value="startup" :disabled="choosing" @change="changeStartup">
              <option value="home">首頁</option>
              <option value="restore">上次的視窗與分頁</option>
              <option value="folder">指定資料夾</option>
            </select>
            <SettingsIcon name="down" />
          </div>
        </div>
        <div v-if="startup === 'folder'" class="extra">
          <div class="row wide">
            <SettingsIcon name="folder" />
            <div class="copy">
              <span class="name path" :title="preferences.folder">{{ preferences.folder }}</span>
            </div>
            <button type="button" class="action" :disabled="choosing" @click="chooseFolder">選擇資料夾</button>
          </div>
        </div>
        <div class="row">
          <SettingsIcon name="windows" />
          <div class="copy">
            <span id="bounds-label" class="name">記住視窗位置與大小</span>
            <span class="sub">下次開啟時，沿用上次關閉時的視窗配置</span>
          </div>
          <SettingsSwitch labelled-by="bounds-label" :checked="preferences.rememberBounds"
            @change="preferences.rememberBounds = $event" />
        </div>
      </section>

      <ContextMenuSettings/>
      <section aria-labelledby="updates-heading">
        <h2 id="updates-heading">程式更新</h2>
        <div class="row wide">
          <SettingsIcon name="update" />
          <div class="copy">
            <span class="name">檔案支配者</span>
            <div role="status" aria-live="polite">
              <span v-if="currentVersion" class="sub">目前版本 {{ currentVersion }}</span>
              <span v-if="status !== 'idle'" class="sub">{{ statusText }}</span>
            </div>
            <span v-if="errorMessage" class="sub error" role="alert">{{ errorMessage }}</span>
          </div>
          <div class="actions">
            <button v-if="status !== 'restart-required'" class="action" type="button"
              :class="{ primary: !availableVersion }" :disabled="updating || status === 'unsupported'"
              @click="checkForUpdates()">{{ status === 'checking' ? '檢查中…' : '檢查更新' }}</button>
            <button v-if="availableVersion" class="action primary" type="button"
              :disabled="updating" @click="showUpdate">
              {{ status === 'restart-required' ? '重新開啟程式' : '查看 v' + availableVersion + ' 更新' }}
            </button>
          </div>
        </div>
        <div class="row">
          <SettingsIcon name="bell" />
          <div class="copy">
            <span id="auto-label" class="name">啟動時檢查更新</span>
            <span class="sub">有新版本時通知我，確認後再下載並安裝</span>
          </div>
          <SettingsSwitch labelled-by="auto-label" :checked="autoCheck" @change="setAutoCheck" />
        </div>
      </section>

      <section aria-labelledby="advanced-heading">
        <h2 id="advanced-heading">進階</h2>
        <button type="button" class="row expand" :class="{ attached: expanded }" :aria-expanded="expanded"
          aria-controls="diagnostics" @click="toggleDiagnostics">
          <SettingsIcon name="log" />
          <span class="copy">
            <span class="name">診斷日誌</span>
            <span class="sub">{{ debugMode ? '除錯模式已開啟' : '啟用除錯模式、開啟或清空日誌' }}</span>
          </span>
          <SettingsIcon name="down" />
        </button>
        <div v-show="expanded" id="diagnostics" ref="diagnostics" class="extra">
          <div v-if="logError" class="row">
            <p role="alert" class="copy sub error">{{ logError }}</p>
            <button class="action" type="button" :disabled="logBusy" @click="loadDiagnostics">重試</button>
          </div>
          <div v-else class="row">
            <div class="copy">
              <span id="debug-label" class="name">除錯模式</span>
              <span class="sub">記錄縮圖快取等診斷資訊，協助排查問題</span>
            </div>
            <SettingsSwitch labelled-by="debug-label" :checked="!!debugMode"
              :disabled="logBusy || debugMode === undefined" @change="changeDebugMode" />
          </div>
          <div class="row wide">
            <div class="copy">
              <span class="name">日誌檔案</span>
              <span class="sub path" :title="debugLogPath">{{ debugLogPath || 'debug.log' }}</span>
            </div>
            <div class="actions">
              <button type="button" class="action" :disabled="logBusy" @click="logAction('open')">開啟日誌</button>
              <button type="button" class="action" :disabled="logBusy" @click="logAction('clear')">清空日誌</button>
            </div>
          </div>
        </div>
      </section>
    </main>
  </div>
</template>

<style scoped>
.settings-scroll {
  --soft-border: color-mix(in srgb, var(--content-primary) 8%, transparent);
  --row-border: color-mix(in srgb, var(--content-primary) 5%, transparent);
  --control-surface: color-mix(in srgb, var(--surface-raised) 93%, var(--content-primary));
  --attached-surface: color-mix(in srgb, var(--surface-panel) 64%, var(--surface-canvas));

  width: 100%;
  min-height: 0;
  flex: 1;
  overflow: auto;
  overscroll-behavior: contain;
  scrollbar-width: thin;
  background: var(--surface-canvas);
  color: var(--content-primary);
  line-height: 1.45;
}
main { max-width: 1060px; margin: 0 auto; padding: 25px clamp(20px, 4.1vw, 44px) 34px; }
h1 { font-size: 1.8rem; line-height: 1.3; font-weight: 650; margin-bottom: 24px; }
section + section { margin-top: 26px; }
h2 { font-size: 0.98rem; font-weight: 600; margin-bottom: 9px; }
button, select { color: inherit; font: inherit; cursor: pointer; }
.row {
  display: flex;
  align-items: center;
  gap: 18px;
  background: var(--surface-panel);
  border: 1px solid var(--row-border);
  border-radius: 5px;
  padding: 14px 20px;
  min-height: 76px;
  width: 100%;
  text-align: left;
  box-shadow: var(--shadow-sm);
}
.copy { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.name { display: block; font-size: 0.96rem; font-weight: 450; }
.sub { display: block; color: var(--content-secondary); font-size: 0.81rem; line-height: 1.5; margin-top: 3px; }
.path { user-select: text; }
.error { color: var(--color-danger); }
.actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; max-width: 55%; }
.action, select {
  min-height: 34px;
  border-radius: 5px;
  background: var(--control-surface);
  border: 1px solid var(--soft-border);
  box-shadow: var(--shadow-sm);
  padding: 6px 16px;
  font-size: 0.88rem;
  line-height: 1.4;
  white-space: nowrap;
}
.primary { background: var(--accent); color: var(--text-on-accent); font-weight: 550; }
.select { position: relative; flex: none; }
select { appearance: none; min-width: 14.8em; padding: 6px 36px 6px 13px; width: 100%; }
button:disabled, select:disabled { cursor: default; opacity: 0.52; }
button:focus-visible, select:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
.select svg { position: absolute; pointer-events: none; right: 12px; width: 15px; top: 50%; transform: translateY(-50%); }
option { background: var(--surface-panel); color: var(--content-primary); }
.expand svg:last-child { width: 17px; height: 17px; }
.expand[aria-expanded="true"] svg:last-child { transform: rotate(180deg); }
.attached { border-radius: 5px 5px 0 0; }
.extra { background: var(--attached-surface); border-radius: 0 0 5px 5px; }
.extra .row { border: none; border-top: 1px solid var(--soft-border); border-radius: 0; min-height: 60px; padding-left: 60px; background: transparent; box-shadow: none; }
.extra + .row, section > .row + .row { margin-top: 4px; }
.action:hover:not(:disabled), select:hover:not(:disabled), .expand:hover { background: var(--surface-hover); }
.primary:hover:not(:disabled) { background: var(--accent-hover); }
@media (max-width: 630px) {
  main { padding: 20px 14px 26px; }
  .row { gap: 12px; padding: 12px 14px; }
  .extra .row { padding-left: 16px; }
  .wide { flex-wrap: wrap; }
  .wide .copy { min-width: calc(100% - 40px); }
  .wide .select, .wide > .actions { margin-left: 34px; max-width: 100%; }
  .wide .select { flex: 1; min-width: 0; }
  .wide select { min-width: 0; }
  .action { padding-inline: 12px; }
}
</style>
