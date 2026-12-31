<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { open } from '@tauri-apps/plugin-dialog'
import { available, commands, initial, kinds, layout, pref, shellOptions, type Kind, type Row } from '../menu'
import { useToast } from '../composables/useToast'
import AppIcon from './AppIcon.vue'
const kind = ref<Kind>('file')
const rows = ref(layout(kind.value)),
  shell = ref<Row[]>([]),
  group = ref<Row>(),
  title = ref('')
const items = computed(() => group.value?.children ?? rows.value)
const working = ref(false)
const { show } = useToast()
watch(kind, (k) => {
  rows.value = layout(k)
  shell.value = []
  group.value = undefined
})
const name = (r: Row) => r.label || r.native?.label || commands[r.id]?.[0] || '分隔線'
function save() {
  try {
    localStorage.setItem(pref(kind.value), JSON.stringify(rows.value))
  } catch {
    show('無法儲存右鍵選單', 'error')
  }
}
function reset() {
  group.value = undefined
  rows.value = initial(kind.value)
  save()
}
function add(row: Row, pos = items.value.length) {
  if (row.id !== '-' && items.value.some((r) => r.id === row.id && name(r) === name(row))) return
  items.value.splice(pos, 0, row)
  save()
}
function createGroup() {
  if (!title.value.trim()) return
  add({ id: 'group', label: title.value.trim(), children: [] })
  title.value = ''
}
function remove(i: number) {
  items.value.splice(i, 1)
  save()
}
function move(i: number, j: number) {
  if (i === j || j < 0 || j >= items.value.length) return
  items.value.splice(j, 0, items.value.splice(i, 1)[0])
  save()
}
let drag: { index?: number; row?: Row } | undefined
function drop(i: number) {
  if (drag?.row) add(drag.row, i)
  if (drag?.index != null) move(drag.index, Math.min(i, items.value.length - 1))
  drag = undefined
}
async function load() {
  const k = kind.value
  working.value = true
  try {
    const pick = await open({
      title: '選擇範例以讀取 Windows 右鍵選單',
      directory: k === 'folder' || k === 'blank',
      multiple: k === 'multiple',
    })
    if (!pick) return
    const paths = Array.isArray(pick) ? pick : [pick]
    const result = await shellOptions(k === 'blank' ? [] : paths, k === 'blank' ? paths[0] : null)
    if (kind.value === k) {
      shell.value = result.map((native) => ({ id: 'shell', native }))
      if (!result.length) show('此範例沒有可加入的 Windows 功能')
    }
  } catch (e) {
    show(String(e), 'error')
  } finally {
    working.value = false
  }
}
</script>
<template>
  <section class="editor">
    <header>
      <h2>右鍵選單</h2>
      <button @click="reset">恢復預設值</button>
    </header>
    <div class="tabs">
      <button v-for="(label, k) in kinds" :key="k" :aria-pressed="kind === k" @click="kind = k">
        {{ label }}
      </button>
    </div>
    <div class="columns">
      <div>
        <h3>可用功能</h3>
        <div class="list">
          <button
            v-for="(row, i) in [...shell, ...available(kind)]"
            :key="i"
            draggable="true"
            @dragstart="drag = { row }"
            @dragend="drag = undefined"
            @click="add(row)"
          >
            <span>{{ name(row) }}</span> {{ items.some((item) => name(row) === name(item)) ? '✓' : '＋' }}
          </button>
        </div>
        <button :disabled="working" @click="load">
          <AppIcon name="folder" :size="15" />選範例讀取 Windows 選單…
        </button>
      </div>
      <div>
        <button v-if="group" @click="group = undefined">‹ 回上層 · {{ group.label }}</button>
        <h3 v-else>目前選單</h3>
        <div class="list" @dragover.prevent @drop.prevent="drop(items.length)">
          <div
            class="entry"
            v-for="(row, i) in items"
            :key="i"
            draggable="true"
            @dragstart="drag = { index: i }"
            @dragend="drag = undefined"
            @drop.stop.prevent="drop(i)"
          >
            <button v-if="row.children" @click="group = row">{{ name(row) }} ›</button>
            <span v-else>{{ row.id === '-' ? '────────' : name(row) }}</span>
            <button title="上移" @click="move(i, i - 1)">↑</button
            ><button title="下移" @click="move(i, i + 1)">↓</button>
            <button title="移除" @click="remove(i)">×</button>
          </div>
          <p v-if="!items.length">從左邊點選或拖入功能</p>
        </div>
        <button @click="add({ id: '-' })">＋ 分隔線</button>
        <form v-if="!group" @submit.prevent="createGroup">
          <input v-model="title" placeholder="子選單名稱" maxlength="30" /><button>新增子選單</button>
        </form>
      </div>
    </div>
  </section>
</template>
<style scoped>
.editor {
  padding: 18px 0;
  font-size: 0.875rem;
}
header,
.tabs,
.entry,
form,
button {
  display: flex;
  align-items: center;
  gap: 5px;
}
h2 {
  font-size: 1.1rem;
}
h3 {
  font-size: 1em;
  padding: 7px;
}
.tabs {
  margin: 10px 0;
}
button {
  cursor: pointer;
  border: 0;
  background: transparent;
  color: inherit;
  padding: 6px;
  border-radius: 5px;
  font: inherit;
  text-align: left;
}
header,
.list > button {
  justify-content: space-between;
}
button:hover,
button[aria-pressed='true'] {
  background: var(--accent-bg-subtle);
  color: var(--accent);
}
.columns {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
  gap: 12px;
}
.list {
  height: 256px;
  overflow: auto;
  border: 1px solid var(--line-default);
  border-radius: var(--radius-sm);
  background: var(--surface-canvas);
  padding: 5px;
}
.list > button,
.entry {
  width: 100%;
  cursor: grab;
}
.entry {
  padding-left: 6px;
  border-bottom: 1px solid var(--line-subtle);
}
.entry:hover {
  background: var(--surface-hover);
}
.entry > :first-child,
input {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}
@media (max-width: 580px) {
  .columns {
    grid-template-columns: 1fr;
  }
  .list {
    height: 180px;
  }
}
input {
  background: var(--surface-input);
  color: inherit;
  padding: 6px;
  border: 1px solid var(--line-default);
}
</style>
