import { createSSRApp, type Component } from 'vue';
import { renderToString, type SSRContext } from '@vue/server-renderer';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api, type ItemType } from '../api';
import { emptyFilter } from '../utils/galleryFilters';
import RuleManager from './RuleManager.vue';
import TagSidebar from './TagSidebar.vue';

const toast = vi.hoisted(() => ({ confirmState: { visible: false }, confirm: vi.fn(), show: vi.fn() }));
vi.mock('../composables/useToast', () => ({ useToast: () => toast }));
vi.mock('../api', () => ({ api: {
  getItemTypes: vi.fn(), updateItemType: vi.fn(), createItemType: vi.fn(),
  indexStatus: vi.fn(), deleteEmptyTags: vi.fn(), getTags: vi.fn(), getTagCounts: vi.fn(),
} }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn().mockResolvedValue([]) }));

const comic: ItemType = {
  id: 1, name: 'comic', displayName: '漫畫', icon: '📁', color: null, isBuiltin: true, example: '',
  tagRules: [{ name: '', matchType: 'prefix', pattern: 'abc', tagName: '作品', groupId: 3 }], extensions: [],
};
const book = { ...comic, id: 2, name: 'book', displayName: '書籍' };

// SSR 不會執行 mounted。保留同一個 setup 實例，直接測試事件處理與未儲存保護。
async function renderPanel<T>(component: Component, props: Record<string, unknown>) {
  let state!: T;
  const app = createSSRApp(component, props);
  app.mixin({ created() {
    if (!this.$parent) state = (this.$ as unknown as { setupState: T }).setupState;
  } });
  const context: SSRContext = {};
  const html = await renderToString(app, context);
  return { state, html: html + (context.teleports?.body ?? '') };
}
interface RuleState {
  initialize(): Promise<void>;
  changeRule(rule?: ItemType): Promise<void>;
  close(): Promise<void>;
  saveRuleSet(): Promise<void>;
  selected: ItemType | null;
  extInput: string;
  dirty: boolean;
  form: ItemType;
}
beforeEach(() => {
  vi.clearAllMocks();
  vi.stubGlobal('localStorage', { getItem: () => null });
  vi.mocked(api.getItemTypes).mockResolvedValue([comic, book]);
});
afterEach(() => { vi.unstubAllGlobals(); });

describe('標籤規則視窗', () => {
  it('根據指定名稱開啟，取消切換和關閉時保留編輯中的分組', async () => {
    const onClose = vi.fn();
    const { state, html } = await renderPanel<RuleState>(RuleManager, { initialRuleName: 'book', onClose });
    expect(html).toContain('aria-modal="true"');
    expect(html).toContain('aria-label="標籤規則"');
    await state.initialize();
    expect(state.selected?.id).toBe(2);
    state.form.tagRules[0]!.groupId = 8;
    toast.confirm.mockResolvedValue(false);
    await state.changeRule(comic);
    await state.changeRule();
    await state.close();
    expect(toast.confirm).toHaveBeenCalledTimes(3);
    expect(state.form.tagRules[0]!.groupId).toBe(8);
    expect(state.selected?.id).toBe(2);
    expect(onClose).not.toHaveBeenCalled();
    toast.confirm.mockResolvedValueOnce(true);
    await state.close();
    expect(onClose).toHaveBeenCalledOnce();
  });
  it('未按 Enter 的副檔名也納入儲存，成功後通知總管並解除未儲存狀態', async () => {
    const onCategorySaved = vi.fn();
    const { state } = await renderPanel<RuleState>(RuleManager, { onCategorySaved });
    await state.initialize();
    state.extInput = '.ZIP';
    expect(state.dirty).toBe(true);
    const updated = { ...comic, extensions: ['zip'] };
    vi.mocked(api.updateItemType).mockResolvedValue(updated);
    vi.mocked(api.getItemTypes).mockResolvedValueOnce([updated]);
    await state.saveRuleSet();
    expect(api.updateItemType).toHaveBeenCalledWith(1, expect.objectContaining({
      extensions: ['zip'], tagRules: comic.tagRules,
    }));
    expect(onCategorySaved).toHaveBeenCalledOnce();
    expect(state.dirty).toBe(false);
  });
  it('無規則時直接新增，儲存失敗仍保留草稿，重試成功才改為編輯', async () => {
    const onCategorySaved = vi.fn();
    vi.mocked(api.getItemTypes).mockResolvedValueOnce([]);
    const { state } = await renderPanel<RuleState>(RuleManager, { onCategorySaved });
    await state.initialize();
    expect(state.selected).toBeNull();
    state.form.name = book.name;
    state.form.displayName = book.displayName;
    vi.mocked(api.createItemType).mockRejectedValueOnce(new Error('唯讀')).mockResolvedValueOnce(book);
    await state.saveRuleSet();
    expect(state.dirty).toBe(true);
    expect(state.form.name).toBe('book');
    expect(onCategorySaved).not.toHaveBeenCalled();
    await state.saveRuleSet();
    expect(onCategorySaved).toHaveBeenCalledOnce();
    expect(state.selected?.name).toBe('book');
    expect(state.dirty).toBe(false);
  });
});

describe('標籤區清理空標籤', () => {
  it('顯示獨立規則入口，取消或索引不完整時不刪除，通過後重新載入並通知總管', async () => {
    const onChanged = vi.fn();
    const { state, html } = await renderPanel<{ cleanEmptyTags(): Promise<void> }>(TagSidebar, {
      filter: emptyFilter(), onChanged,
    });
    expect(html).toContain('標籤規則');
    expect(html).toContain('更多');
    expect(html).not.toContain('清理空標籤');
    toast.confirm.mockResolvedValueOnce(false).mockResolvedValue(true);
    await state.cleanEmptyTags();
    expect(api.indexStatus).not.toHaveBeenCalled();
    vi.mocked(api.indexStatus).mockResolvedValueOnce('partial').mockResolvedValueOnce('damaged').mockResolvedValueOnce('ok');
    await state.cleanEmptyTags();
    await state.cleanEmptyTags();
    expect(api.deleteEmptyTags).not.toHaveBeenCalled();
    expect(onChanged).not.toHaveBeenCalled();
    vi.mocked(api.deleteEmptyTags).mockResolvedValue(2);
    vi.mocked(api.getTags).mockResolvedValue([]);
    vi.mocked(api.getTagCounts).mockResolvedValue([]);
    await state.cleanEmptyTags();
    expect(api.deleteEmptyTags).toHaveBeenCalledOnce();
    expect(api.getTags).toHaveBeenCalledOnce();
    expect(onChanged).toHaveBeenCalledWith([]);
    expect(toast.show).toHaveBeenCalledWith('已刪除 2 個空標籤', 'success');
  });
});
