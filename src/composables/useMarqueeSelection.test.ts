import { describe, expect, it } from 'vitest'
import { marqueePaths, marqueeRange } from './useMarqueeSelection'

const items = Array.from({ length: 1000 }, (_, index) => ({
  path: String(index), name: String(index), isDir: false, fileSize: 1, extension: null, modifiedTime: null,
}))
const list = { left: 0, top: 40, width: 640, height: 34, columns: 1, inset: 0 }
const grid = { left: 2, top: 4, width: 140, height: 200, columns: 3, inset: 4 }

describe('mouse rectangle selection', () => {
  it('selects all four rows when dragging from blank space upwards beside the filenames', () => {
    const range = marqueeRange({x: 410, y: 430}, {x: 205, y: 40}, list, 4)
    expect(marqueePaths(items, 1, range, [], false)).toEqual(['0', '1', '2', '3'])
  })

  it('uses the entire scrolled range and excludes the next row at an exact boundary', () => {
    const range = marqueeRange({x: 300, y: 74}, {x: 300, y: 40 + 34 * 801}, list, items.length)
    const selected = marqueePaths(items, 1, range, [], false)
    expect(selected).toHaveLength(800)
    expect(selected[0]).toBe('1')
    expect(selected.at(-1)).toBe('800')
  })

  it('respects grid columns, gutters and a partially filled last row', () => {
    const range = marqueeRange({x: 140, y: 200}, {x: 425, y: 620}, grid, 7)
    expect(marqueePaths(items.slice(0, 7), 3, range, [], false)).toEqual(['4', '5'])
    const gutter = marqueeRange({x: 140, y: 15}, {x: 144, y: 350}, grid, 7)
    expect(marqueePaths(items, 3, gutter, [], false)).toEqual([])
  })

  it('adds or toggles against the selection at pointer down', () => {
    const range = marqueeRange({x: 5, y: 46}, {x: 60, y: 100}, list, 5)
    expect(marqueePaths(items, 1, range, ['1', '3'], true)).toEqual(['3', '0'])
    expect(marqueePaths(items, 1, range, ['1', '3'], false)).toEqual(['1', '3', '0'])
  })
})
