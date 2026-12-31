<script setup lang="ts">
import { computed, ref, onMounted, onUnmounted, nextTick, watch } from 'vue';
import { api, type Tag } from '../api';
import { useToast } from '../composables/useToast';
import { useTags } from '../composables/useTags';
import { useTagShortcuts } from '../composables/useTagShortcuts';
import { dragPaths, isFileDrag } from '../composables/useFileOperations';
import TagItem from './TagItem.vue';
import AppIcon from './AppIcon.vue';
import { emptyFilter, groupKeys, tagGroups, singleTag, filterIds, type SavedFilter, type GalleryFilter, type TagFilter, type TagGroup } from '../utils/galleryFilters';
import {
  addConditions, groupTree, getTagGroups, changeTagGroup, selectTags, deleteTagsGlobal, applyTags, savedKey, savedTagFilters,
  startTagDrag, draggedTags, hasTagDrag, dragCount, type TagBatchReport, type TagFolder, type GroupChange,
} from '../tagGroups';

const props = defineProps<{ filter: TagFilter; current?: GalleryFilter }>();
const emit = defineEmits<{
  (e: 'update:filter', filter: TagFilter): void;
  (e: 'changed', tags: Tag[]): void;
  (e: 'editRules'): void;
  (e: 'openTab', id: number): void;
  (e: 'applySaved', filter: GalleryFilter): void;
}>();
const { show, confirm } = useToast();
const { pinned, togglePin } = useTagShortcuts();
const { tags, tagCounts, searchQuery, filteredTags, hideEmptyTags, loadTags: refreshTags } = useTags();
const groups = ref<TagFolder[]>([]);
const selected = ref<number[]>([]);
const scope = ref<number | null>(null);
const anchor = ref<number>();
const busy = ref(false);
const moreOpen = ref(false);
const moreButton = ref<HTMLButtonElement>();
const cleanButton = ref<HTMLButtonElement>();
const allOpen = ref(true);
const saved = ref(savedTagFilters());
const report = ref<TagBatchReport>();
const known = computed(() => new Set(tags.value.map(t => t.id)));
const canLoad = (entry: SavedFilter) => filterIds(entry.tags).every(id => known.value.has(id));
const word = computed(() => searchQuery.value.trim().toLowerCase());
const tree = computed(() => groupTree(groups.value, true));
const labels = computed(() => {
  const m = new Map<number, TagGroup>();
  for (const key of groupKeys) for (const id of props.filter[key]) m.set(id, key);
  return m;
});
const sections = computed(() => {
  const nodes = groupTree(groups.value, !!word.value);
  const byId = new Map(filteredTags.value.map(t => [t.id, t]));
  const result = nodes.map(group => ({
    ...group,
    items: group.tagIds.map(id => byId.get(id)).filter((t): t is Tag => !!t),
  })).filter(g => !word.value || g.items.length || g.path.toLowerCase().includes(word.value));
  return [
    ...result,
    { id: null, parentId: null, depth: 0, name: '所有標籤', path: '所有標籤', expanded: allOpen.value, items: filteredTags.value },
  ];
});
const selection = (id: number) => selected.value.includes(id) ? selected.value : [id];
const menu = ref<{ x: number; y: number; tag?: Tag; folder?: TagFolder }>();
const edit = ref<{ kind: 'tag' | 'group' | 'rename' | 'renameGroup' | 'save'; title: string; value: string; id: number | null }>();
const input = ref<HTMLInputElement>();
const moveTarget = ref<number | null>(null);
const groupSearch = ref('');
const choices = computed(() => tree.value.filter(g => g.path.toLowerCase().includes(groupSearch.value.trim().toLowerCase())));
const dropLabel = ref('');
const dropTarget = ref<number>();
const close = () => { menu.value = undefined; };
const clear = () => { selected.value = []; scope.value = null; anchor.value = undefined; };
watch([searchQuery, hideEmptyTags], clear);
let epoch = 0;
async function loadTags() {
  const version = ++epoch;
  saved.value = savedTagFilters();
  await Promise.all([refreshTags(), getTagGroups().then(data => {
    if (version === epoch) groups.value = data;
  }).catch(error => show(String(error), 'error'))]);
  if (version === epoch) selected.value = selected.value.filter(id => known.value.has(id));
}
defineExpose({ loadTags });
function toggleMore() {
  moreOpen.value = !moreOpen.value;
  if (moreOpen.value) void nextTick(() => cleanButton.value?.focus());
}
function leaveMore(event: FocusEvent) {
  if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) moreOpen.value = false;
}
function dismissMore() {
  moreOpen.value = false;
  moreButton.value?.focus();
}
async function cleanEmptyTags() {
  dismissMore();
  if (busy.value) return;
  busy.value = true;
  try {
    if (!await confirm('確定清理所有沒有資料的標籤？檔案與資料夾都會保留。', {
      confirmLabel: '清理空標籤', cancelLabel: '取消',
    })) return;
    if (await api.indexStatus() !== 'ok') {
      show('索引尚未完整，請先在目錄頁重建標籤索引。', 'error');
      return;
    }
    const deleted = await api.deleteEmptyTags();
    await loadTags();
    emit('changed', tags.value);
    show(`已刪除 ${deleted} 個空標籤`, 'success');
  } catch (error) {
    show(`清理空標籤失敗：${error}`, 'error');
  } finally {
    busy.value = false;
  }
}
async function perform(work: () => Promise<unknown>) {
  if (busy.value) return;
  busy.value = true;
  close();
  try { await work(); }
  catch (e) { show(String(e), 'error', 9000); }
  finally {
    await loadTags();
    emit('changed', tags.value);
    busy.value = false;
  }
}
function modify(input: GroupChange) {
  return perform(() => changeTagGroup(input));
}
function pick(e: MouseEvent, id: number, folder: number | null) {
  const order = sections.value.find(g => g.id === folder)?.items.map(t => t.id) ?? [];
  selected.value = selectTags(order, selected.value, id, scope.value === folder ? anchor.value : undefined, e.ctrlKey || e.metaKey, e.shiftKey);
  if (!e.shiftKey || scope.value !== folder || anchor.value === undefined) anchor.value = id;
  scope.value = folder;
}
function search(id: number) {
  emit('applySaved', { tags: singleTag(id), search: '', frequent: false });
  close();
}
function addSearch(group: TagGroup) {
  emit('update:filter', addConditions(props.filter, group, selected.value));
  close();
}
function popup(e: MouseEvent, id: number | null, tag?: Tag) {
  if (tag && (!selected.value.includes(tag.id) || scope.value !== id)) pick(e, tag.id, id);
  if (!tag) { clear(); scope.value = id; }
  const folder = groups.value.find(g => g.id === id);
  menu.value = { x: Math.max(4, Math.min(e.clientX, window.innerWidth - 248)), y: Math.max(4, Math.min(e.clientY, window.innerHeight - 436)), tag, folder };
  moveTarget.value = folder?.parentId ?? null;
  groupSearch.value = '';
}
function begin(kind: NonNullable<typeof edit.value>['kind'], title: string, id: number | null = null, value = '') {
  close();
  edit.value = { kind, title, value, id };
  void nextTick(() => { input.value?.focus(); input.value?.select(); });
}
async function submit() {
  const state = edit.value;
  const name = state?.value.trim();
  if (!state || !name || busy.value) return;
  const { kind, id } = state;
  edit.value = undefined;
  if (kind === 'save') {
    const existing = savedTagFilters();
    if (existing.some(f => f.name === name) && !await confirm('更新已儲存的「' + name + '」？')) return;
    storeFilters([{ name, search: props.current?.search ?? '', frequent: props.current?.frequent ?? false, tags: props.filter }, ...existing.filter(f => f.name !== name)]);
  } else if (kind === 'tag') {
    if (id === null) await perform(() => api.createTag(name));
    else await modify({ action: 'createTag', name, id });
  } else if (kind === 'group') {
    await modify({ action: 'create', name, parentId: id });
  } else if (kind === 'renameGroup' && id !== null) {
    await modify({ action: 'rename', name, id });
  } else if (kind === 'rename' && id !== null) {
    const other = tags.value.find(t => t.id !== id && t.name === name);
    if (!other) await perform(() => api.renameTag(id, name));
    else if (await confirm('已有「' + name + '」。合併兩個標籤及其分組？')) await perform(() => api.mergeTags(id, other.id));
  }
}
function storeFilters(next: SavedFilter[]) {
  try { localStorage.setItem(savedKey, JSON.stringify(next)); saved.value = next; }
  catch { show('無法儲存篩選', 'error'); }
}
async function removeSaved(name: string) {
  if (await confirm('移除已儲存的「' + name + '」？')) storeFilters(savedTagFilters().filter(f => f.name !== name));
}
async function removeSelected() {
  close();
  const ids = [...selected.value];
  if (!ids.length) return;
  if (scope.value !== null) {
    await modify({ action: 'members', id: scope.value, tagIds: ids, add: false });
  } else {
    const names = tags.value.filter(t => ids.includes(t.id)).map(t => t.name);
    if (!await confirm('從所有已索引位置永久刪除 ' + ids.length + ' 個標籤？\n' + names.slice(0, 8).join('、') + (ids.length > 8 ? '…' : '') + '\n不會刪除檔案。', { confirmLabel: '永久刪除', cancelLabel: '取消' })) return;
    await perform(async () => { report.value = await deleteTagsGlobal(ids); });
  }
  clear();
}
async function deleteFolder(group: TagFolder) {
  close();
  try {
    const affected = (await api.getItemTypes()).filter(type => type.tagRules.some(rule => rule.groupId === group.id));
    const warning = affected.length ? '\n「' + affected.map(t => t.displayName).join('、') + '」仍會貼標，請在規則設定重新指定分組。' : '';
    if (await confirm('刪除分組「' + group.name + '」？標籤都會保留，子組移到上一層。' + warning)) {
      await modify({ action: 'delete', id: group.id });
    }
  } catch (error) { show('檢查分組規則失敗 ' + String(error), 'error'); }
}
function reorder(group: TagFolder, offset: number) {
  const siblings = groups.value.filter(g => g.parentId === group.parentId);
  const index = siblings.findIndex(g => g.id === group.id);
  if (!siblings[index + offset]) return;
  void modify({ action: 'move', id: group.id, parentId: group.parentId, before: siblings[index + (offset < 0 ? -1 : 2)]?.id });
}
function tagKey(e: KeyboardEvent, tag: Tag, folder: number | null) {
  if (e.key === 'Enter') { e.preventDefault(); search(tag.id); return; }
  if (e.key !== 'Delete' && e.key !== 'F2') return;
  e.preventDefault();
  if (!selected.value.includes(tag.id) || folder !== scope.value) { selected.value = [tag.id]; scope.value = folder; }
  if (e.key === 'Delete') void removeSelected();
  else begin('rename', '重新命名標籤', tag.id, tag.name);
}
let timer: ReturnType<typeof setTimeout> | undefined;
function leave() { clearTimeout(timer); timer = undefined; dropLabel.value = ''; dropTarget.value = undefined; }
function hoverFolder(event: DragEvent, id: number | null, expanded: boolean) {
  if (!hasTagDrag(event) && !isFileDrag(event)) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
  if (id !== null && hasTagDrag(event)) dropLabel.value = '加入此組 · ' + dragCount(event, true) + ' 個標籤';
  if (expanded || timer) return;
  timer = setTimeout(() => {
    if (id === null) allOpen.value = true;
    else void modify({ action: 'expand', id, expanded: true });
  }, 500);
}
function dropGroup(event: DragEvent, id: number | null) {
  leave();
  const ids = draggedTags(event);
  if (id !== null && ids.length) void modify({ action: 'members', id, tagIds: ids, add: true });
}
function hoverTag(event: DragEvent, id: number) {
  if (!isFileDrag(event)) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
  dropTarget.value = id;
  dropLabel.value = selection(id).length + ' 個標籤 → ' + dragCount(event) + ' 個項目';
}
function dropFiles(event: DragEvent, id: number) {
  leave();
  if (!isFileDrag(event)) return;
  const paths = dragPaths(event);
  if (paths.length) void perform(() => applyTags(paths, selection(id)));
}
function storageChange(e: StorageEvent) { if (e.key === savedKey) saved.value = savedTagFilters(); }
onMounted(() => { void loadTags(); window.addEventListener('storage', storageChange); window.addEventListener('dragend', leave); });
onUnmounted(() => { leave(); window.removeEventListener('dragend', leave); window.removeEventListener('storage', storageChange); });
</script>

<template>
  <section class="tag-panel" aria-label="標籤" @keydown.esc="close">
    <div class="tag-tools">
      <button class="rule-entry" type="button" aria-haspopup="dialog" @click="emit('editRules')">
        <AppIcon name="adjust" :size="16" />標籤規則
      </button>
      <div @focusout="leaveMore" @keydown.esc.prevent.stop="dismissMore">
        <button ref="moreButton" type="button" class="more-entry" aria-haspopup="menu"
          :aria-expanded="moreOpen" @click="toggleMore" @keydown.down.prevent="toggleMore">
          <AppIcon name="more" :size="16" />更多
        </button>
        <div v-if="moreOpen" class="more-list" role="menu" aria-label="更多">
          <button ref="cleanButton" type="button" role="menuitem" :disabled="busy" @click="cleanEmptyTags">
            清理空標籤
          </button>
        </div>
      </div>
    </div>
    <header>
      <input v-model="searchQuery" type="search" placeholder="搜尋標籤或分組" aria-label="搜尋標籤或分組" />
      <button title="新增分組" aria-label="新增分組" @click="begin('group','新增分組')">＋組</button>
      <button title="新增標籤" aria-label="新增標籤" @click="begin('tag','新增標籤')">＋</button>
    </header>
    <div class="controls">
      <label><input v-model="hideEmptyTags" type="checkbox" /> 隱藏空標籤</label>
      <button v-if="labels.size" @click="emit('update:filter',emptyFilter())">清除條件</button>
    </div>
    <div class="tag-scroll">
      <div class="heading">
        <span>儲存篩選</span>
        <button title="儲存目前篩選" aria-label="儲存目前篩選" @click="begin('save','儲存目前篩選')">＋</button>
      </div>
      <div v-for="entry in saved" :key="entry.name" class="heading">
        <button class="saved" :disabled="!canLoad(entry)" :title="canLoad(entry) ? entry.name : '包含已刪除的標籤'" @click="emit('applySaved', entry)">{{ entry.name }}</button>
        <button :aria-label="'刪除篩選 ' + entry.name" @click="removeSaved(entry.name)">×</button>
      </div>
      <template v-for="section in sections" :key="section.id ?? 'all'">
        <div class="heading" :style="{paddingLeft: Math.min(40,section.depth * 12) + 'px'}"
          @dragover.stop="hoverFolder($event,section.id,section.expanded)" @dragleave="leave"
          @drop.prevent.stop="dropGroup($event,section.id)" @contextmenu.prevent="popup($event,section.id)">
          <button class="fold" :title="section.path" :aria-expanded="section.expanded || !!word"
            @click="section.id === null ? allOpen = !allOpen : modify({ action:'expand', id:section.id, expanded:!section.expanded })">
            <span aria-hidden="true">{{ section.expanded || word ? '⌄' : '›' }}</span>
            <span class="name">{{ section.name }}</span><small>{{ section.items.length }}</small>
          </button>
          <button :aria-label="section.name + ' 選項'" @click="popup($event, section.id)">⋯</button>
        </div>
        <div v-if="section.expanded || word" :style="{paddingLeft: Math.min(42,(section.depth + 1) * 12) + 'px'}">
          <TagItem v-for="tag in section.items" :key="tag.id" :tag="tag" :group="labels.get(tag.id)" :pinned="pinned.includes(tag.id)"
            :selected="selected.includes(tag.id)" :class="{ target: dropTarget === tag.id }" :count="tagCounts.get(tag.id)"
            @click="pick($event,tag.id,section.id)" @dblclick.prevent="search(tag.id)"
            @mousedown.middle.prevent @auxclick.middle.prevent="emit('openTab',tag.id)"
            @keydown="tagKey($event,tag,section.id)" @contextmenu.prevent="popup($event,section.id,tag)"
            @dragstart="startTagDrag($event,selection(tag.id))" @dragover.stop="hoverTag($event,tag.id)"
            @dragleave="leave" @drop.prevent.stop="dropFiles($event,tag.id)" />
          <p v-if="!section.items.length && !word">{{ section.id === null ? '沒有可顯示的標籤' : '拖入標籤或從選單新增' }}</p>
        </div>
      </template>
      <p v-if="word && !filteredTags.length">沒有符合的標籤</p>
    </div>
    <footer :class="{ dropping: !!dropLabel }" role="status">
      {{ dropLabel || (selected.length ? '已選取 ' + selected.length + ' 個標籤' : '雙擊搜尋 · 右鍵加入條件') }}
    </footer>

    <Teleport to="body">
      <div v-if="menu" class="tag-overlay menu-back" @pointerdown.self="close" @contextmenu.prevent="close" @keydown.esc.stop="close">
        <div class="tag-popup" :style="{ top: menu.y + 'px', left: menu.x + 'px' }" @contextmenu.prevent>
          <template v-if="menu.tag">
            <strong>已選取 {{ selected.length }} 個標籤</strong>
            <button v-for="key in groupKeys" :key="key" @click="addSearch(key)">加入「{{ tagGroups[key] }}」</button>
            <button @click="togglePin(menu.tag.id);close()">{{ pinned.includes(menu.tag.id) ? '取消釘選' : '釘選標籤' }}</button>
            <button @click="begin('rename','重新命名標籤',menu.tag.id,menu.tag.name)">重新命名或合併…</button>
            <button class="danger" @click="removeSelected">{{ menu.folder ? '從此組移除' : '永久刪除…' }}</button>
            <template v-if="tree.length">
              <strong>加入分組</strong>
              <input v-model="groupSearch" type="search" placeholder="搜尋分組" @keydown.stop />
              <button v-for="g in choices" :key="g.id" :title="g.path"
                @click="modify({action:'members',id:g.id,tagIds:[...selected],add:true})">{{ g.path }}</button>
            </template>
          </template>
          <template v-else>
            <button @click="begin('tag','新增標籤',menu.folder?.id)">新增標籤…</button>
            <button @click="begin('group',menu.folder ? '新增子分組' : '新增分組',menu.folder?.id)">{{ menu.folder ? '新增子分組' : '新增分組' }}…</button>
            <template v-if="menu.folder">
              <button @click="begin('renameGroup','重新命名分組',menu.folder.id,menu.folder.name)">重新命名…</button>
              <button @click="reorder(menu.folder,-1);close()">上移</button>
              <button @click="reorder(menu.folder,1);close()">下移</button>
              <label>移動至
                <select v-model="moveTarget" aria-label="上層分組">
                  <option :value="null">最上層</option>
                  <option v-for="g in tree" :key="g.id" :value="g.id" :disabled="g.id === menu.folder.id">{{ g.path }}</option>
                </select>
              </label>
              <button @click="modify({action:'move',id:menu.folder.id,parentId:moveTarget})">確認移動</button>
              <button class="danger" @click="deleteFolder(menu.folder)">刪除分組…</button>
            </template>
          </template>
        </div>
      </div>
      <div v-if="edit" class="tag-overlay" @keydown.stop @keydown.esc="edit = undefined" @pointerdown.self="edit = undefined">
        <form class="tag-dialog" role="dialog" aria-modal="true" :aria-label="edit.title" @submit.prevent="submit">
          <strong>{{ edit.title }}</strong>
          <input ref="input" v-model="edit.value" :aria-label="edit.title" placeholder="輸入名稱" required />
          <div><button type="button" @click="edit = undefined">取消</button><button type="submit" :disabled="!edit.value.trim()">確定</button></div>
        </form>
      </div>
      <div v-if="report" class="tag-overlay" @pointerdown.self="report = undefined" @keydown.esc.stop="report = undefined">
        <div class="tag-dialog" role="dialog" aria-modal="true" aria-label="全域刪除結果">
          <strong>已更新 {{ report.updated.length }} 項 · 失敗 {{ report.failures.length }} 項 · 略過 {{ report.skipped }} 項</strong>
          <p v-if="report.failures.length">未完成的關聯與標籤已保留，不會自動重試。</p>
          <div class="results">
            <p v-for="line in report.failures" :key="line" class="danger">{{ line }}</p>
            <p v-for="path in report.updated" :key="path">已移除 · {{ path }}</p>
          </div>
          <button @click="report = undefined">關閉</button>
        </div>
      </div>
    </Teleport>
  </section>
</template>

<style scoped>
.tag-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  font-size: clamp(12px, .8125rem, 17px);
  color: var(--content-primary);
  overflow: hidden;
}
header, .controls, .heading, .fold { display: flex; align-items: center; gap: 4px; }
header { padding: 10px 8px 4px; }
.controls { padding: 2px 10px; justify-content: space-between; color: var(--content-secondary); font-size: clamp(11px, .75rem, 15px); }
input[type="checkbox"] { vertical-align: middle; accent-color: var(--accent); }
input:not([type="checkbox"]), select {
  min-width: 0;
  width: 100%;
  font: inherit;
  border: 1px solid var(--line-default);
  border-radius: var(--radius-sm);
  background: var(--surface-input);
  color: var(--content-primary);
  padding: 6px;
}
button {
  color: inherit;
  font: inherit;
  background: transparent;
  border: none;
  border-radius: var(--radius-sm);
  min-height: 28px;
  padding: 4px 7px;
  white-space: nowrap;
  cursor: pointer;
}
button:hover { background: var(--surface-hover); }
button:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
button:disabled { opacity: 0.5; }
.tag-tools, .rule-entry, .more-entry { display: flex; align-items: center; gap: 6px; }
.tag-tools {
  position: relative;
  flex-wrap: wrap;
  padding: 6px 8px 0;
  font-size: clamp(12px, .83rem, 18px);
}
.rule-entry {
  flex: 1;
  justify-content: center;
  color: var(--accent);
  background: var(--accent-bg-subtle);
  border: 1px solid var(--accent-border);
  font-weight: 600;
}
.more-entry[aria-expanded="true"] { background: var(--surface-hover); }
.more-list {
  position: absolute;
  z-index: 2;
  top: calc(100% + 3px);
  right: 8px;
  padding: 5px;
  border: 1px solid var(--line-default);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-popover);
  background: var(--bg-elevated);
}
.more-list button { padding-inline: 16px; }
.tag-scroll { flex: 1; min-height: 0; overflow: auto; padding: 4px 7px 8px; }
.heading { justify-content: space-between; color: var(--content-secondary); margin-top: 3px; }
.heading > span { padding-left: 8px; }
.name, .saved, .tag-popup button { overflow: hidden; text-overflow: ellipsis; text-align: start; }
.fold, .saved { flex: 1; min-width: 0; }
.fold { gap: 7px; font-weight: 600; color: var(--content-primary); }
small { color: var(--content-secondary); font-size: clamp(11px, .75rem, 15px); font-weight: 400; }
.tag-scroll p, footer { font-size: clamp(11px, .75rem, 15px); padding: 8px; color: var(--content-secondary); }
footer { border-top: 1px solid var(--line-default); }
.target { outline: 2px solid var(--accent); outline-offset: -2px; }
.dropping { background: var(--accent-bg-subtle); color: var(--accent); }
.tag-overlay {
  position: fixed;
  inset: 0;
  z-index: 1500;
  display: grid;
  place-items: center;
  background: var(--bg-overlay-strong);
  color: var(--content-primary);
  font-size: clamp(12px, .8125rem, 17px);
}
.menu-back { background: transparent; }
.tag-dialog, .tag-popup {
  border: 1px solid var(--line-default);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-popover);
  background: var(--bg-elevated);
  display: flex;
  flex-direction: column;
}
.tag-popup { position: fixed; width: min(240px, 98vw); padding: 5px; overflow-y: auto; max-height: min(428px, 96vh); }
.tag-popup button { flex: none; }
.tag-popup strong, .tag-popup label { padding: 6px; }
.tag-dialog { width: min(460px, 90vw); max-height: 84vh; gap: 12px; padding: 20px; }
.tag-dialog button { color: var(--accent); }
.tag-dialog > div:not(.results) { display: flex; justify-content: flex-end; gap: 10px; }
.results { overflow-y: auto; overflow-wrap: anywhere; user-select: text; }
.results p { padding-block: 3px; }
.danger { color: var(--color-danger); }
</style>
