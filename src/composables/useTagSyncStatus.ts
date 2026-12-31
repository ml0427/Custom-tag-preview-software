import { computed, onMounted, onUnmounted, provide, ref, shallowRef, type InjectionKey } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export interface TagSyncStatus {
  pending: boolean
  error: string | null
  revision: number
}

export function createTagSyncStatus() {
  const latest = shallowRef<TagSyncStatus>()
  const retrying = ref(false)
  const connectionError = ref('')
  const retryError = ref('')
  let unlisten: UnlistenFn | undefined
  let disposed = false

  function accept(status: TagSyncStatus) {
    if (disposed || (latest.value && status.revision <= latest.value.revision)) return
    latest.value = status
    connectionError.value = retryError.value = ''
  }

  async function connect() {
    try {
      // Listen first. An event can arrive before the initial snapshot returns.
      if (!unlisten) {
        const stop = await listen<TagSyncStatus>('tag-sync-status', e => accept(e.payload))
        if (disposed) return stop()
        unlisten = stop
      }
      accept(await invoke<TagSyncStatus>('tag_sync_status'))
    } catch (error) {
      if (!disposed && !latest.value) connectionError.value = String(error)
    }
  }

  async function retry() {
    if (disposed || retrying.value) return
    const failed = latest.value
    if (!connectionError.value && (!failed?.error || failed.pending)) return
    retrying.value = true
    retryError.value = ''
    try {
      if (connectionError.value) await connect()
      else {
        // The command only schedules work. Only a status update can clear the error.
        await invoke('retry_tag_sync')
        if (!disposed && latest.value === failed) await connect()
      }
    } catch (error) {
      if (!disposed && latest.value === failed) retryError.value = '無法重試：' + String(error)
    } finally {
      retrying.value = false
    }
  }

  function dispose() {
    disposed = true
    unlisten?.()
    unlisten = undefined
  }

  const pending = computed(() => !!latest.value?.pending)
  const label = computed(() => connectionError.value ? '無法讀取同步狀態' : '標籤同步失敗')
  const retryLabel = computed(() => connectionError.value ? '重試讀取同步狀態' : '重試標籤同步')
  const error = computed(() => [connectionError.value || latest.value?.error, retryError.value].filter(Boolean).join('\n'))
  return { connect, dispose, pending, label, retryLabel, error, retrying, retry }
}

export const tagSyncKey: InjectionKey<ReturnType<typeof createTagSyncStatus>> = Symbol('tagSync')

// One subscription per explorer window, shared between all tabs and views.
export function provideTagSyncStatus() {
  const sync = createTagSyncStatus()
  provide(tagSyncKey, sync)
  onMounted(sync.connect)
  onUnmounted(sync.dispose)
}
