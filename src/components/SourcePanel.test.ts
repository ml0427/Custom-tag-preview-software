import { createSSRApp } from 'vue';
import { renderToString } from '@vue/server-renderer';
import { afterEach, describe, expect, it, vi } from 'vitest';


describe('workspace navigation', () => {
  afterEach(() => vi.unstubAllGlobals());
  it('shows quick access and disks without a permanent import button', async () => {
    vi.stubGlobal('localStorage', { getItem: (key:string) => key === 'ctp:quick-access' ? JSON.stringify(['D:/Albums']) : null });
    const { default: SourcePanel } = await import('./SourcePanel.vue');
    const html = await renderToString(createSSRApp(SourcePanel, { selectedPath: 'D:/Albums', drives: ['C:/'] }));
    for (const label of ['我的最愛', 'Albums', '本機磁碟', 'C:/']) expect(html).toContain(label);
    for (const label of ['首頁', '新增目錄', '開啟資料夾', '重建標籤索引', '設定目前資料夾規則']) expect(html).not.toContain(label);
    expect(html).not.toContain('<footer');
    expect(html).not.toContain('匯入');
    expect(html).toContain('取消釘選');
    expect(html.indexOf('啟用功能管理')).toBeGreaterThan(html.indexOf('</nav>'));
    expect(html).toContain('aria-haspopup="dialog"');
    expect(html).toContain('D:/Albums');
  });
  it('only offers manual pin import inside the collapsed home customisation', async () => {
    vi.stubGlobal('localStorage', { getItem: () => null });
    const { default: HomeView } = await import('./HomeView.vue');
    const html = await renderToString(createSSRApp(HomeView, { drives: [], tags: [] }));
    const label = '匯入 Windows 釘選資料夾';
    const details = html.match(/<details\b([^>]*)>([\s\S]*?)<\/details>/);
    expect(details?.[1]).not.toMatch(/\bopen\b/);
    expect(details?.[2]).toContain('自訂首頁');
    expect(details?.[2]).toContain(label);
    expect(html.split(label)).toHaveLength(2);
    expect(html.slice(html.indexOf('</details>'))).not.toContain('匯入');
  });
  it('keeps drive errors visible without adding a footer', async () => {
    const { default: SourcePanel } = await import('./SourcePanel.vue');
    const html = await renderToString(createSSRApp(SourcePanel, { selectedPath: null, drives: [], driveError: '無法讀取磁碟' }));
    expect(html).toContain('無法讀取磁碟');
    expect(html).toContain('啟用功能管理');
    expect(html).not.toContain('type="text"');
    expect(html).not.toContain('開啟資料夾');
  });
});
