import { beforeEach, describe, expect, it, vi } from 'vitest'
import { changeLayout, crumbs, currentLayout, displayName, locationFor, makeTab, navigate, normalizeTabPanes, parentOf, readView, saveView, travel, uniquePaths } from './explorer'
import { singleTag } from './galleryFilters'

describe('Explorer windows', () => {
  beforeEach(() => {
    const map = new Map<string,string>()
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => map.get(key) ?? null,
      setItem: (key: string, value: string) => map.set(key,value),
    })
  })
  it('keeps duplicate paths in separate tabs isolated and round trips the selected paths, page and scroll', () => {
    const a = makeTab('D:\\books')
    const b = makeTab('D:\\books')
    a.workspace.current.selected.push('D:\\books\\book.zip')
    a.workspace.current.scroll.list = 456
    a.workspace.current.view.columns.pop()
    expect(a.id).not.toEqual(b.id)
    expect(b.workspace.current.selected).toEqual([])
    expect(b.workspace.current.scroll).toEqual({})
    expect(a.workspace.current.view.columns).not.toEqual(b.workspace.current.view.columns)
    navigate(a.workspace, locationFor('E:\\photos'))
    const query = { tags: singleTag(7), search: '漫畫', frequent: true }
    navigate(a.tags,locationFor(null,query))
    a.tags.current.page = 3
    const restored = JSON.parse(JSON.stringify(a)) as typeof a
    travel(restored.workspace,'back')
    expect(restored.workspace.current.scroll.list).toBe(456)
    expect(restored.workspace.current.selected).toEqual(['D:\\books\\book.zip'])
    expect(restored.tags.current.page).toBe(3)
    expect(restored.tags.current.search).toBe('漫畫')
    travel(restored.tags,'back')
    expect(restored.tags.current.tags.all).toEqual([])
    travel(restored.tags,'forward')
    expect(restored.tags.current.tags.all).toEqual([7])
    navigate(restored.workspace, locationFor('F:\\'))
    expect(restored.workspace.forward).toEqual([])
  })
  it('新資料夾、搜尋及標籤預設使用詳細資料，舊的全域圖示設定不再套用', () => {
    localStorage.setItem('gallery:workspace:view-mode', 'grid')
    localStorage.setItem('gallery:tags:view-mode', 'grid')
    localStorage.setItem('gallery:workspace:cover-size', '200')
    const filter = { tags: singleTag(7), search: '照片', frequent: false }
    const tab = makeTab('D:/新目錄', filter)
    for (const location of [tab.workspace.current, tab.tags.current, locationFor('D:/其他', filter)]) {
      expect(currentLayout(location.view)).toBe('details')
      expect(location.view.viewMode).toBe('list')
    }
    expect(tab.workspace.current.view.coverSize).toBe(200)
  })
  it('保留自選的標籤檢視、父層設定及子目錄覆寫', () => {
    const view = readView(null)
    changeLayout(view, 'large')
    saveView(null, view)
    saveView('D:/圖片', view, true)
    changeLayout(view, 'list')
    saveView('D:/圖片/原稿', view)
    expect(currentLayout(readView(null))).toBe('large')
    expect(currentLayout(readView('D:/圖片/相簿'))).toBe('large')
    expect(currentLayout(readView('D:/圖片/原稿'))).toBe('list')
    expect(currentLayout(readView('D:/文件'))).toBe('details')
  })
  it('還原舊分頁時，缺少檢視設定才回到詳細資料', () => {
    const tab = makeTab('D:/舊目錄')
    Reflect.deleteProperty(tab.workspace.current.view, 'viewMode')
    Reflect.deleteProperty(tab.workspace.current.view, 'layout')
    changeLayout(tab.tags.current.view, 'tiles')
    normalizeTabPanes(tab)
    expect(currentLayout(tab.workspace.current.view)).toBe('details')
    expect(currentLayout(tab.tags.current.view)).toBe('tiles')
  })
  it('inherits the closest parent defaults but keeps explicit overrides', () => {
    const base = readView('D:\\books')
    saveView('D:\\books',{ ...base, coverSize: 240, widths:{date:190} },true)
    expect(readView('d:/BOOKS/A/B')).toMatchObject({coverSize:240,widths:{date:190}})
    saveView('d:/books/A',{...base,coverSize:160},true)
    saveView('D:\\books\\A\\B',{...base,coverSize:205})
    expect(readView('d:/books/A/B').coverSize).toBe(205)
    expect(readView('d:/books/A/C').coverSize).toBe(160)
    expect(readView('d:/books2/A').coverSize).toBe(150)
  })
  it('舊的目錄、繼承和標籤檢視只將詳細資料窗格移轉為預覽', () => {
    const base = { ...readView(null), layout: 'details', pane: 'details', widths: { name: 222 } }
    const raw = JSON.stringify(base)
    localStorage.setItem('ctp:view:one:d:\\books', raw)
    localStorage.setItem('ctp:view:children:d:\\books', raw)
    localStorage.setItem('ctp:view:one:tags', raw)
    for (const path of ['D:/Books', 'D:/Books/Sub', null]) {
      expect(readView(path)).toEqual({ ...base, pane: 'preview' })
    }
    expect(localStorage.getItem('ctp:view:one:d:\\books')).toBe(raw)
    saveView('D:/Books/Sub', { ...readView('D:/Books/Sub'), pane: null })
    expect(readView('D:/Books/Sub').pane).toBeNull()
    expect(readView('D:/Other').pane).toBeUndefined()
  })
  it('還原兩個面板的目前位置及前後歷史，保留預覽關閉與選取狀態', () => {
    const tab = makeTab('D:/Books')
    for (const history of [tab.workspace, tab.tags]) {
      history.back.push(locationFor('D:/a'))
      history.forward.push(locationFor('D:/b'))
      history.current.selected = ['D:/Books/1.zip']
      for (const location of [history.back[0], history.current, history.forward[0]]) {
        Object.assign(location.view, { pane: 'details', layout: 'details' })
      }
    }
    tab.tags.forward[0].view.pane = null
    normalizeTabPanes(tab)
    normalizeTabPanes(tab)
    for (const history of [tab.workspace, tab.tags]) {
      expect(history.current.selected).toEqual(['D:/Books/1.zip'])
      expect(history.current.view).toMatchObject({ layout: 'details', pane: 'preview' })
      expect(history.back[0].view.pane).toBe('preview')
    }
    expect(tab.workspace.forward[0].view.pane).toBe('preview')
    expect(tab.tags.forward[0].view.pane).toBeNull()
  })
  it('handles drive and share roots and excludes internal metadata', () => {
    expect(crumbs('C:\\books\\vol1')).toEqual(['C:\\','C:\\books','C:\\books\\vol1'])
    expect(parentOf('\\\\server\\share')).toBeNull()
    expect(uniquePaths(['D:\\A','d:/a/','D:\\.ctp\\private','D:\\B'])).toEqual(['D:\\A','D:\\B'])
    expect(displayName('a.b.zip',false,false)).toBe('a.b')
    expect(displayName('a.b.zip',true,false)).toBe('a.b.zip')
    expect(displayName('.gitignore',false,false)).toBe('.gitignore')
  })
})
