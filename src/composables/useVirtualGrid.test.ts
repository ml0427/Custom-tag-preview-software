import { describe, expect, it } from 'vitest';
import {
  getGridMetrics,
  getVirtualGridRange,
} from './useVirtualGrid';

describe('useVirtualGrid helpers', () => {
  it.each([
    ['extraLarge',200,4,254],['large',120,7,174],['medium',72,10,126],
    ['small',18,5,28],['list',16,1,24],['tiles',48,3,72],['content',48,1,76],
  ] as const)('keeps the %s icon and row pitch synchronized', (layout, icon, columns, pitch) => {
    const metrics = getGridMetrics(1000,layout,icon);
    expect(metrics).toMatchObject({icon,columns,pitch});
    const range = getVirtualGridRange(10000,columns,pitch,120000,780);
    expect(range.startIndex).toBeGreaterThan(0);
    expect(range.endIndex - range.startIndex).toBeLessThanOrEqual((Math.ceil(780/pitch)+5) * columns);
    expect(range.bottomSpacerHeight + range.topSpacerHeight + (range.endRow-range.startRow)*pitch)
      .toBe(Math.ceil(10000/columns)*pitch);
    expect(getGridMetrics(65,layout,icon).columns).toBe(1);
  });

  it('respects old saved zoom settings and cover-only or detailed density', () => {
    expect(getGridMetrics(960,undefined,150).icon).toBe(150);
    expect(getGridMetrics(960,'medium',0).icon).toBe(72);
    expect(getGridMetrics(960,'large',120,'cover').pitch).toBe(132);
    expect(getGridMetrics(960,'large',120,'organize').pitch).toBe(238);
    expect(getGridMetrics(960,'tiles',200,'cover')).toMatchObject({icon:48,pitch:72});
  });

  it('reserves a permanent tag row only where the standard card needs it', () => {
    for (const layout of ['medium', 'large', 'extraLarge'] as const) {
      const normal = getGridMetrics(1024, layout, 140, 'standard');
      const tagged = getGridMetrics(1024, layout, 140, 'standard', true);
      expect(tagged).toEqual({ ...normal, pitch: normal.pitch + 26 });
    }
    for (const density of ['organize', 'cover'] as const) {
      expect(getGridMetrics(990, 'large', 120, density, true)).toEqual(getGridMetrics(990, 'large', 120, density));
    }
    expect(getGridMetrics(960, 'list', 120, 'standard', true).pitch).toBe(24);
  });

  it('renders a bounded overscanned window for a 10,000 item collection', () => {
    const range = getVirtualGridRange(10_000, 8, 320, 120_000, 900, 2);

    expect(range.totalRows).toBe(1_250);
    expect(range.startIndex).toBe(2_984);
    expect(range.endIndex).toBe(3_040);
    expect(range.endIndex - range.startIndex).toBeLessThanOrEqual(64);
    expect(range.topSpacerHeight).toBe(range.startRow * 320);
    expect(range.bottomSpacerHeight).toBe((range.totalRows - range.endRow) * 320);
  });

  it('clamps a restored scroll position when the list becomes shorter', () => {
    const range = getVirtualGridRange(3, 2, 320, 120_000, 900, 2);

    expect(range.startRow).toBe(0);
    expect(range.startIndex).toBe(0);
    expect(range.endIndex).toBe(3);
    expect(range.topSpacerHeight).toBe(0);
  });

  it('reaches the final item of a single-column list', () => {
    const range = getVirtualGridRange(10_000,1,24,240000,480);
    expect(range.totalRows).toBe(10000);
    expect(range.startIndex).toBe(9980);
    expect(range.endIndex).toBe(10000);
    expect(range.bottomSpacerHeight).toBe(0);
  });
});
