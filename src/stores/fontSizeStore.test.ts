import { describe, expect, it } from 'vitest'
import { normalizeFontSize, parseFontSize } from './fontSizeStore'

describe('字級設定', () => {
  it('保留舊版偏好和全部整數字級', () => {
    expect(['small', 'medium', 'large'].map(parseFontSize)).toEqual([14, 16, 18])
    for (let px = 12; px <= 24; px++) expect(parseFontSize(String(px))).toBe(px)
  })
  it('拒絕損壞的偏好，輸入限制為 12–24 的整數', () => {
    expect([null, '', '25', '13.5', '-1', 'NaN'].map(parseFontSize)).toEqual(Array(6).fill(16))
    expect([11, 16.6, 40, NaN].map(normalizeFontSize)).toEqual([12, 17, 24, 16])
  })
})
