import { describe, expect, it } from 'vitest';
import { createSSRApp } from 'vue';
import { renderToString } from '@vue/server-renderer';
import { coversAllDrives } from '../utils/indexScope';
import RebuildDialog from './RebuildDialog.vue';

const drives = ['C:/', 'D:/'];
const render = (folder: string | null) => renderToString(createSSRApp(RebuildDialog, {
  drives, folder, status: 'damaged',
}));

describe('index recovery', () => {
  it('selects all local drives by default when prompted to recover a damaged index', async () => {
    const html = await render(null);
    expect(html).toContain('搜尋索引損壞');
    expect(html.match(/ checked/g)).toHaveLength(2);
    expect(html).toContain('加入資料夾');
  });

  it('does not include unrelated drives for a right-click rebuild', async () => {
    const html = await render('D:/日本漫畫');
    expect(html).toContain('D:/日本漫畫');
    expect(html).not.toContain('C:/');
    expect(html.match(/ checked/g)).toHaveLength(1);
  });

  it('never turns a partial or scoped repair into a full machine rebuild', () => {
    expect(coversAllDrives(null, drives, ['d:\\', 'C:/', 'Y:/Albums'])).toBe(true);
    expect(coversAllDrives(null, drives, ['D:/', 'C:/Albums'])).toBe(false);
    expect(coversAllDrives('D:/', drives, drives)).toBe(false);
    expect(coversAllDrives(null, [], ['C:/'])).toBe(false);
  });
});
