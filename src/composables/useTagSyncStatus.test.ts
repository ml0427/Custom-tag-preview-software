import { createSSRApp } from 'vue'
import { renderToString } from '@vue/server-renderer'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createTagSyncStatus, tagSyncKey, type TagSyncStatus } from './useTagSyncStatus'
import TagSyncIndicator from '../components/TagSyncIndicator.vue'

const { invoke, listen } = vi.hoisted(() => ({ invoke: vi.fn(), listen: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('@tauri-apps/api/event', () => ({ listen }))
const status = (revision: number, pending = false, error: string | null = null) => ({ revision, pending, error })
const render = (sync: ReturnType<typeof createTagSyncStatus>) =>
  renderToString(createSSRApp(TagSyncIndicator).provide(tagSyncKey, sync))

describe('搬檔標籤同步狀態', () => {
  const listeners = new Set<(event: { payload: TagSyncStatus }) => void>()
  function emit(payload: TagSyncStatus) {
    listeners.forEach(fn => fn({ payload }))
  }
  beforeEach(() => {
    listeners.clear()
    invoke.mockReset()
    listen.mockReset().mockImplementation(async (_, fn) => {
      listeners.add(fn)
      return () => listeners.delete(fn)
    })
  })

  it('各窗先註冊監聽，延遲快照和過時事件不蓋過最新進度，完成後不顯示', async () => {
    const a = createTagSyncStatus()
    const b = createTagSyncStatus()
    invoke.mockImplementationOnce(async () => {
      emit(status(3, true))
      return status(1, false, '過時訊息')
    }).mockResolvedValueOnce(status(3, true))
    await Promise.all([a.connect(), b.connect()])
    expect(listen).toHaveBeenCalledWith('tag-sync-status', expect.any(Function))
    expect(invoke).toHaveBeenCalledWith('tag_sync_status')
    expect(await render(a)).toContain('正在同步標籤…')
    expect(b.pending.value).toBe(true)
    emit(status(4))
    emit(status(2, true))
    expect(a.pending.value).toBe(false)
    expect(await render(b)).not.toContain('同步')
    a.dispose()
    b.dispose()
    expect(listeners.size).toBe(0)
  })

  it('保留完整錯誤，排程重試不視為成功，並阻止重複點擊', async () => {
    const sync = createTagSyncStatus()
    const problem = status(5, false, '部分失敗\nD:\\長路徑\\項目.txt')
    invoke.mockResolvedValueOnce(problem).mockResolvedValueOnce(undefined).mockResolvedValueOnce(problem)
    await sync.connect()
    const html = await render(sync)
    expect(html).toContain('標籤同步失敗')
    expect(html).toContain(problem.error)
    expect(html).toContain('重試標籤同步')
    await Promise.all([sync.retry(), sync.retry()])
    expect(invoke.mock.calls.map(([cmd]) => cmd)).toEqual(['tag_sync_status', 'retry_tag_sync', 'tag_sync_status'])
    expect(sync.error.value).toBe(problem.error)
    emit(status(6, true))
    expect(sync.pending.value).toBe(true)
    expect(sync.error.value).toBe('')
    expect(listeners.size).toBe(1)
    sync.dispose()
  })

  it('重試失敗保留原錯誤，但舊重試的延遲失敗不影響新狀態', async () => {
    const sync = createTagSyncStatus()
    invoke.mockResolvedValueOnce(status(7, false, '檔案忙碌')).mockRejectedValueOnce('連線中斷')
    await sync.connect()
    await sync.retry()
    expect(sync.error.value).toContain('檔案忙碌\n無法重試：連線中斷')
    invoke.mockImplementationOnce(async () => { emit(status(8)); throw new Error('old') })
    await sync.retry()
    expect(sync.error.value).toBe('')
    sync.dispose()
  })

  it('視窗在監聽註冊中關閉也會解除訂閱', async () => {
    const sync = createTagSyncStatus()
    const setup = sync.connect()
    sync.dispose()
    await setup
    expect(listeners.size).toBe(0)
    expect(invoke).not.toHaveBeenCalled()
  })

  it('初始狀態讀取失敗時只重讀，不重送搬檔或同步作業', async () => {
    const sync = createTagSyncStatus()
    invoke.mockRejectedValueOnce('暫時無法讀取').mockResolvedValueOnce(status(0))
    await sync.connect()
    expect(await render(sync)).toContain('無法讀取同步狀態')
    await sync.retry()
    expect(invoke.mock.calls.map(([cmd]) => cmd)).toEqual(['tag_sync_status', 'tag_sync_status'])
    expect(sync.error.value).toBe('')
    sync.dispose()
  })
})
