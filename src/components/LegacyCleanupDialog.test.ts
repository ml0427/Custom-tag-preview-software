import { createSSRApp } from 'vue'
import { renderToString } from '@vue/server-renderer'
import { describe, expect, it } from 'vitest'
import LegacyCleanupDialog, { type LegacyCleanupStatus } from './LegacyCleanupDialog.vue'

const sample: LegacyCleanupStatus = {
  database: 1, thumbnails: 2048, icons: 1, bytes: 1048576,
  migrationDetected: false,
}
const render = (status: LegacyCleanupStatus | string) =>
  renderToString(createSSRApp(LegacyCleanupDialog, { status }))

describe('舊版資料清理', () => {
  it.each([false, true])('有資料庫一律先確認移轉，移轉跡象為 %s', async migrationDetected => {
    const html = await render({ ...sample, migrationDetected })
    expect(html).toContain(migrationDetected ? '仍無法確認所有標籤都已移轉' : '未偵測到標籤移轉紀錄')
    expect(html).toContain('清理不會移轉標籤')
    expect(html).toContain('.ctp 資料與程式設定都會保留')
    expect(html).toContain('手動建立的舊捷徑')
    expect(html).toContain('1 MB')
    expect(html).toContain('Windows 資源回收筒')
    expect(html).not.toMatch(/<button[^>]*>移至資源回收筒/)
    expect(html).toMatch(/<button[^>]*autofocus[^>]*>本次略過/)
    expect(html).toContain('aria-label="關閉，本次略過"')
    expect(html).toContain('按 Esc 或關閉視窗，下次啟動時會再詢問')
    expect(html).toContain('選擇「保留舊資料」後就不再詢問')
    expect(html).toContain('>保留舊資料</button>')
    expect(html).toMatch(/<input[^>]*type="checkbox"/)
    expect(html).not.toContain(' checked')
    expect(html).toMatch(/<button[^>]*disabled[^>]*>清除舊資料/)
  })

  it('只有快取時不要求確認資料庫移轉，也不提示捷徑風險', async () => {
    const html = await render({ ...sample, database: 0, icons: 0 })
    expect(html).toContain('縮圖快取')
    expect(html).toMatch(/<button[^>]*autofocus[^>]*>本次略過/)
    expect(html).not.toContain('舊捷徑')
    expect(html).not.toContain('type="checkbox"')
    expect(html).not.toContain('disabled')
    expect(html).toContain('清除舊資料')
    expect(html).not.toMatch(/<button[^>]*>移至資源回收筒/)
  })

  it('檢查失敗仍可重試，未取得資料清單時不提供清除', async () => {
    const html = await render('無法讀取資料夾')
    expect(html).toContain('無法讀取資料夾')
    expect(html).toContain('重新檢查')
    expect(html).toMatch(/<button[^>]*autofocus[^>]*>本次略過/)
    expect(html).not.toContain('清除舊資料')
  })
})
