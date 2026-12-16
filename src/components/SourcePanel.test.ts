import { createSSRApp } from 'vue';
import { renderToString } from '@vue/server-renderer';
import { describe, expect, it } from 'vitest';
import type { Source } from '../api';
import type { SourceStatus } from '../composables/useSources';
import SourcePanel from './SourcePanel.vue';

const render = (sourceStatus: SourceStatus, sources: Source[] = []) => renderToString(
  createSSRApp(SourcePanel, { selectedPath: null, sourceStatus, sources }),
);

describe('workspace source status', () => {
  it('does not report zero sources while the initial request is pending or failed', async () => {
    const pending = await render('loading');
    expect(pending).toContain('正在讀取工作目錄');
    expect(pending).not.toContain('尚未新增任何目錄');
    expect(pending).not.toContain('panel-count');
    const failed = await render('error');
    expect(failed).toContain('重新讀取');
    expect(failed).not.toContain('尚未新增任何目錄');
  });

  it('only uses the empty state after a successful empty read', async () => {
    expect(await render('ready')).toContain('尚未新增任何目錄');
    const loaded = await render('ready', [{ id: 1, path: 'D:/Albums', lastSync: null }]);
    expect(loaded).toContain('Albums');
    expect(loaded).not.toContain('尚未新增任何目錄');
  });
});
