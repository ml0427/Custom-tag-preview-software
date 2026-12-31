import { describe, expect, it } from 'vitest'
import { initial, options, type Native, type Row } from './menu'

describe('custom explorer menus', () => {
  const zip: Native = { label: '7-Zip', verb: '', submenu: true }
  const scan: Native = { label: '使用 Microsoft Defender 掃描...', verb: 'scan', submenu: false }
  const lock: Native = { label: 'What is locking this file?', verb: 'lock', submenu: false }
  it('keeps system open first and reader second only for readable selections', () => {
    for (const kind of ['file', 'folder'] as const) {
      const entries = (read: boolean) =>
        options(initial(kind), [], 'full', true, read, false).map(row => row.id)
      expect(entries(true).slice(0, 2)).toEqual(['open', 'read'])
      expect(entries(false)).not.toContain('read')
    }
  })
  it('hides manual tagging and empty groups without hiding automatic rules', () => {
    const rows: Row[] = [
      { id: 'group', label: '標籤', children: [{id: 'quickTags'}, {id: 'parse'}] },
      ...initial('folder'),
    ]
    const items = options(rows, [], 'thumbs', false, false, true)
    const ids = items.map(item => item.id)
    for (const id of ['group', 'quickTags', 'parse']) expect(ids).not.toContain(id)
    expect(ids).toContain('rules')
    expect(ids.join('')).not.toContain('--')
    expect(items.find(item => item.id === 'features')?.children?.slice(0, 2)
      .map(item => item.checked)).toEqual([false, true])
    expect(items.find(item => item.id === 'pin')?.label).toBe('從我的最愛移除')
  })
  it('deduplicates built-in Windows shortcuts and omits unavailable commands', () => {
    const rows = [...initial('file'), {id: 'shell', native: zip}]
    const items = options(rows, [zip, scan, lock], undefined, true, false, false)
    expect(items.flatMap(row => row.native ? [row.native] : [])).toEqual([zip, scan, lock])
    const fallback = options(rows, [], undefined, true, false, false)
    expect(fallback.some(row => row.native)).toBe(false)
    expect(fallback.at(-1)?.id).toBe('native')
  })
  it('requires the configured label, verb and submenu type to match', () => {
    const rows = [{id: 'shell', native: scan}]
    for (const change of [{label: 'other'}, {verb: 'other'}, {submenu: true}]) {
      expect(options(rows, [{...scan, ...change}], undefined, true, false, false)).toEqual([])
    }
  })
})
