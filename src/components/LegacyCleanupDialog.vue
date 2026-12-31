<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { formatSize } from '../utils/format'

export interface LegacyCleanupStatus {
  database: number
  thumbnails: number
  icons: number
  bytes: number
  backupDir: string
  migrationDetected: boolean
}

const props = defineProps<{ status: LegacyCleanupStatus | string }>()
const emit = defineEmits<{ (event: 'close'): void }>()
const dialog = ref<HTMLDialogElement>()
const safeButton = ref<HTMLButtonElement>()
const pathField = ref<HTMLTextAreaElement>()
const info = ref(typeof props.status === 'string' ? null : props.status)
const error = ref(typeof props.status === 'string' ? props.status : '')
const busy = ref<'check' | 'keep' | 'clean' | null>(null)
const confirmed = ref(false)
const backup = ref('')
const copyHint = ref('')
const needsConfirmation = computed(() => !!info.value?.database)
const count = (n: number) => n.toLocaleString('zh-TW')

onMounted(() => dialog.value?.showModal())
onBeforeUnmount(() => dialog.value?.close())

async function retryCheck() {
  if (busy.value || info.value) return
  busy.value = 'check'
  try {
    info.value = await invoke<LegacyCleanupStatus | null>('legacy_cleanup_status')
    if (!info.value) return emit('close')
    error.value = ''
  } catch (reason) {
    error.value = String(reason)
  } finally {
    busy.value = null
    await nextTick()
    safeButton.value?.focus()
  }
}

async function decide(cleanup: boolean) {
  if (busy.value || backup.value || !info.value || (cleanup && needsConfirmation.value && !confirmed.value)) return
  busy.value = cleanup ? 'clean' : 'keep'
  error.value = ''
  try {
    const path = await invoke<string | null>('legacy_cleanup_decide', { cleanup })
    if (!path) return emit('close')
    backup.value = path
  } catch (reason) {
    error.value = String(reason)
  } finally {
    busy.value = null
    await nextTick()
    safeButton.value?.focus()
  }
}

function cancel() {
  if (busy.value) return
  if (backup.value || !info.value) emit('close')
  else void decide(false)
}

async function copyPath() {
  try {
    await navigator.clipboard.writeText(backup.value)
    copyHint.value = '已複製備份路徑。'
  } catch {
    pathField.value?.focus()
    pathField.value?.select()
    copyHint.value = '已選取路徑，請按 Ctrl+C 複製。'
  }
}
</script>

<template>
  <dialog ref="dialog" aria-modal="true" aria-labelledby="legacy-title" aria-describedby="legacy-summary"
    @cancel.prevent="cancel" @keydown.stop>
    <template v-if="backup">
      <h2 id="legacy-title">已備份並清除舊版資料</h2>
      <p id="legacy-summary">請妥善保存這份 ZIP 備份。</p>
      <textarea ref="pathField" aria-label="ZIP 備份完整路徑" readonly rows="3" :value="backup" />
      <p v-if="copyHint" role="status">{{ copyHint }}</p>
      <footer>
        <button type="button" @click="copyPath">複製備份路徑</button>
        <button ref="safeButton" type="button" class="primary" @click="emit('close')">關閉</button>
      </footer>
    </template>

    <template v-else-if="info">
      <h2 id="legacy-title">要清理舊版資料嗎？</h2>
      <p id="legacy-summary">清理會先將下列檔案備份成一個 ZIP，逐檔驗證後再清除原檔。清理不會移轉標籤，現有的 .ctp 資料與程式設定都會保留。</p>
      <dl>
        <div v-if="info.database"><dt>舊版資料庫</dt><dd>{{ count(info.database) }} 個檔案</dd></div>
        <div v-if="info.thumbnails"><dt>縮圖快取</dt><dd>{{ count(info.thumbnails) }} 個檔案</dd></div>
        <div v-if="info.icons"><dt>舊版專用圖示</dt><dd>{{ count(info.icons) }} 個檔案</dd></div>
        <div class="total"><dt>原檔總大小</dt><dd>{{ info.bytes ? formatSize(info.bytes) : '0 B' }}</dd></div>
      </dl>
      <p v-if="info.icons">移除舊版專用圖示後，手動建立的舊捷徑可能無法顯示原本的圖示。</p>
      <p>備份資料夾<span class="path">{{ info.backupDir }}</span></p>
      <div v-if="needsConfirmation" class="warning">
        <strong>{{ info.migrationDetected ? '請確認舊標籤是否已全部移轉' : '未偵測到標籤移轉紀錄' }}</strong>
        <p v-if="info.migrationDetected">有部分移轉跡象，仍無法確認所有標籤都已移轉。</p>
        <p>如果尚未移轉，或不確定舊標籤是否已經存入 .ctp，請選「保留舊資料」。</p>
        <label><input v-model="confirmed" type="checkbox" :disabled="!!busy" />我確認需要的舊標籤都已移轉，或已不需要舊標籤。</label>
      </div>
      <p>選擇「保留舊資料」或按 Esc，之後不再詢問。</p>
      <p v-if="busy" role="status">{{ busy === 'clean' ? '正在備份、驗證並清理，請勿關閉程式…' : '正在儲存選擇…' }}</p>
      <p v-if="error" role="alert">{{ error }}</p>
      <footer>
        <button v-if="error" type="button" @click="emit('close')">本次略過</button>
        <button ref="safeButton" type="button" class="primary" autofocus :disabled="!!busy" @click="decide(false)">保留舊資料</button>
        <button type="button" :disabled="!!busy || (needsConfirmation && !confirmed)" @click="decide(true)">備份並清除</button>
      </footer>
    </template>

    <template v-else>
      <h2 id="legacy-title">無法檢查舊版資料</h2>
      <p id="legacy-summary">這次不會清除任何檔案。可以重新檢查，或留到下次啟動時再試。</p>
      <p role="alert">{{ error }}</p>
      <footer>
        <button ref="safeButton" type="button" autofocus class="primary" :disabled="!!busy" @click="cancel">本次略過</button>
        <button type="button" :disabled="!!busy" @click="retryCheck">{{ busy ? '檢查中…' : '重新檢查' }}</button>
      </footer>
    </template>
  </dialog>
</template>

<style scoped>
dialog {
  width: min(540px, calc(100vw - 40px));
  max-height: calc(100vh - 40px);
  margin: auto;
  padding: 22px 24px;
  overflow: auto;
  border: 1px solid var(--line-default);
  border-radius: var(--radius-lg);
  color: var(--content-primary);
  background: var(--surface-raised);
  box-shadow: var(--shadow-modal);
  font-size: clamp(13px, .85rem, 19px);
  line-height: 1.55;
}
dialog::backdrop { background: var(--bg-scrim); }
h2 { font-size: 1.1rem; }
p { margin-top: 9px; color: var(--content-secondary); }
dl, .warning { margin-top: 14px; padding: 10px 14px; background: var(--surface-panel); border-radius: var(--radius-md); }
dl div { display: flex; gap: 8px; justify-content: space-between; }
dd { font-variant-numeric: tabular-nums; }
.total { border-top: 1px solid var(--line-default); margin-top: 6px; padding-top: 6px; font-weight: 600; }
.path, textarea, [role="alert"] { display: block; overflow-wrap: anywhere; user-select: text; color: var(--content-primary); }
textarea { width: 100%; padding: 8px; margin-top: 10px; resize: vertical; font: inherit; background: var(--surface-panel); border: 1px solid var(--line-default); border-radius: var(--radius-sm); }
.warning { border-left: 3px solid var(--color-warning); background: var(--color-warning-bg-subtle); }
.warning p { color: inherit; margin-top: 3px; }
label { display: flex; align-items: flex-start; gap: 8px; margin-top: 10px; cursor: pointer; }
input { flex: none; margin-top: .3em; accent-color: var(--accent); }
[role="alert"] { color: var(--color-danger); white-space: pre-wrap; }
footer { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 10px; margin-top: 18px; }
button { padding: 7px 14px; border: 1px solid var(--line-default); color: inherit; background: var(--surface-panel); border-radius: var(--radius-sm); font: inherit; }
button:disabled { opacity: .5; cursor: not-allowed; }
button:hover:not(:disabled) { border-color: var(--accent); }
.primary { background: var(--accent); color: var(--text-on-accent); }
:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
</style>
