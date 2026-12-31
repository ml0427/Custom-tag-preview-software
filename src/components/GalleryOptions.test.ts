import { createSSRApp } from 'vue'
import { renderToString } from '@vue/server-renderer'
import { describe, expect, it, vi } from 'vitest'
import { changeLayout, currentLayout, resizeIcons, type View } from '../utils/explorer'
import GalleryOptions from './GalleryOptions.vue'

vi.mock('../composables/useExplorer', () => ({
  preferences: {}, visibility: { hidden:false, system:false, extensions:true },
}))
const initial = (): View => ({
  sortBy:'name', sortDir:'asc', viewMode:'list', coverSize:150, density:'standard',
  widths:{name:240}, columns:['thumb','date'],
})
describe('檢視選單', () => {
  it('保留八種檢視及詳細資料表格，窗格只有預覽開關', async () => {
    const html = await renderToString(createSSRApp(GalleryOptions, {view:initial()}))
    for (const label of ['超大圖示','大圖示','中圖示','小圖示','清單','詳細資料','並排','內容','預覽窗格','顯示'])
      expect(html).toContain(label)
    expect(html).not.toContain('詳細資料窗格')
    expect(html.match(/role="menuitemcheckbox"/g)).toHaveLength(1)
    expect(html.match(/role="menuitemradio"/g)).toHaveLength(8)
    expect(html.match(/aria-checked="true"/g)).toHaveLength(1)
    expect(html).not.toMatch(/沉浸瀏覽|資料整理|標準瀏覽/)
  })
  it('預覽窗格與詳細資料表格可同時勾選，切換版面不改變開關', async () => {
    const view = initial()
    view.pane = 'preview'
    const html = await renderToString(createSSRApp(GalleryOptions, {view}))
    expect(html).toMatch(/role="menuitemcheckbox" aria-checked="true"/)
    expect(html.match(/aria-checked="true"/g)).toHaveLength(2)
    changeLayout(view, 'large')
    expect(view.pane).toBe('preview')
    view.pane = null
    changeLayout(view, 'details')
    expect(view.pane).toBeNull()
  })
  it('保留舊偏好，縮放後同步圖示選項，切回詳細資料保留欄寬', () => {
    const v = initial()
    expect(currentLayout(v)).toBe('details')
    v.viewMode='grid'
    expect(currentLayout(v)).toBe('large')
    for (const mode of ['small','list','tiles','content','extraLarge','medium'] as const) {
      changeLayout(v,mode)
      expect(currentLayout(v)).toBe(mode)
    }
    expect(v.coverSize).toBe(72)
    resizeIcons(v,210)
    expect(currentLayout(v)).toBe('extraLarge')
    changeLayout(v,'details')
    expect(currentLayout(v)).toBe('details')
    expect(v.widths.name).toBe(240)
  })
})
