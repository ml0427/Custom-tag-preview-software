import { createSSRApp } from 'vue'
import { renderToString } from '@vue/server-renderer'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import SettingsPanel from './SettingsPanel.vue'

const { preferences, updater } = vi.hoisted(() => ({
  preferences: { startup: 'home', folder: '', rememberBounds: false },
  updater: {
    currentVersion: '1.2.3', availableVersion: '', autoCheck: true, busy: false,
    status: 'idle', statusText: '', errorMessage: '',
    setAutoCheck: vi.fn(), checkForUpdates: vi.fn(), showUpdate: vi.fn(),
  },
}))
vi.mock('../composables/useExplorer', () => ({ preferences }))
vi.mock('../composables/useAppUpdater', () => ({ useAppUpdater: () => updater }))

const render = () => renderToString(createSSRApp(SettingsPanel))

describe('SettingsPanel', () => {
  beforeEach(() => {
    Object.assign(preferences, { startup: 'home', folder: '', rememberBounds: false })
    Object.assign(updater, { status: 'idle', availableVersion: '', statusText: '', errorMessage: '' })
  })

  it('shows one title, real version and collapsed diagnostics without management or display controls', async () => {
    const html = await render()
    expect(html.match(/<h1\b/g)).toHaveLength(1)
    expect(html).toContain('啟動與視窗')
    expect(html).toContain('目前版本 1.2.3')
    expect(html).toContain('啟動時檢查更新')
    expect(html).toContain('aria-expanded="false"')
    expect(html).toMatch(/id="diagnostics"[^>]*display:none/)
    expect(html).not.toMatch(/標籤規則|資料夾管理|清空空標籤|副檔名|外觀|返回總管/)
  })

  it('shows the saved folder only when the folder mode has a path', async () => {
    preferences.startup = 'folder'
    expect(await render()).not.toContain('選擇資料夾')
    preferences.folder = 'D:\\Books'
    const html = await render()
    expect(html).toContain('選擇資料夾')
    expect(html).toContain(preferences.folder)
    preferences.startup = 'restore'
    expect(await render()).not.toContain(preferences.folder)
  })

  it('lets the user reopen an available update and retry a required restart', async () => {
    Object.assign(updater, { status: 'available', availableVersion: '2.3.4' })
    expect(await render()).toContain('查看 v2.3.4 更新')
    Object.assign(updater, { status: 'restart-required', errorMessage: '請重新開啟' })
    const html = await render()
    expect(html).toContain('重新開啟程式')
    expect(html).toContain('請重新開啟')
    expect(html).not.toMatch(/>\s*檢查更新\s*<\/button>/)
  })
})
