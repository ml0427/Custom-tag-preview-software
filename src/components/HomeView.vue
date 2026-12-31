<script setup lang="ts">
import { ref, computed, watch } from 'vue'
import type { Tag } from '../api'
import { savedTagFilters } from '../tagGroups'
import { singleTag, type GalleryFilter } from '../utils/galleryFilters'
import { readJSON, label } from '../utils/explorer'
import { useTagShortcuts } from '../composables/useTagShortcuts'
import { favorites, pin, togglePin, importPins } from '../composables/useExplorer'
import { beginFileDrag, dragPaths, dropFiles, isFileDrag } from '../composables/useFileOperations'
import { diskSpace } from '../platform'
import { formatSize } from '../utils/format'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ drives:string[]; tags:Tag[] }>()
const emit = defineEmits<{
  (e:'select'|'openTab',path:string): void
  (e:'filter', filter:GalleryFilter): void
  (e:'tagTab', id:number): void
}>()
const titles = { folders:'快速存取', tags:'常用標籤', saved:'儲存篩選', drives:'本機磁碟' } as const
type Section = keyof typeof titles
const defaults = (Object.keys(titles) as Section[]).map(id => ({ id, visible:true, expanded:true }))
const sections = ref(readJSON('ctp:home', defaults))
watch(sections, value => localStorage.setItem('ctp:home', JSON.stringify(value)), {deep:true})
function shift(index:number,delta:number) {
  const items = sections.value
  const [item] = items.splice(index,1)
  items.splice(index+delta,0,item)
}
const spaces = ref<Record<string,{free:number;total:number}>>({})
watch(() => props.drives, drives => {
  for (const p of drives) void diskSpace(p).then(s => { spaces.value[p] = s }).catch(() => {})
}, { immediate:true })
const { pinned, recent } = useTagShortcuts()
const frequent = computed(() => Array.from(new Set([...pinned.value,...recent.value]))
  .flatMap(id => props.tags.find(tag => tag.id === id) ?? []))
function drop(e:DragEvent,path:string,folder:boolean) {
  if (folder && e.dataTransfer?.types.includes('application/x-ctp-pin')) pin(dragPaths(e),path)
  else if (isFileDrag(e)) void dropFiles(e,path)
}
function start(e:DragEvent,path:string,folder:boolean) {
  beginFileDrag(e,[path])
  if (folder) e.dataTransfer?.setData('application/x-ctp-pin',path)
}
</script>
<template>
  <div class="home">
    <details>
      <summary>自訂首頁</summary>
      <div v-for="(section,i) in sections" :key="section.id" class="config">
        <label><input v-model="section.visible" type="checkbox"/> {{titles[section.id]}}</label>
        <button :disabled="i===0" title="上移" @click="shift(i,-1)">↑</button>
        <button :disabled="i===sections.length-1" title="下移" @click="shift(i,1)">↓</button>
      </div>
      <div class="pin-import">
        <button type="button" @click="importPins">匯入 Windows 釘選資料夾</button>
      </div>
    </details>
    <section v-for="section in sections.filter(s=>s.visible)" :key="section.id">
      <header>
        <button :aria-expanded="section.expanded" @click="section.expanded=!section.expanded">
          <AppIcon name="chevron-right" :size="14"/>{{titles[section.id]}}
        </button>
      </header>
      <div v-if="section.expanded" class="tiles">
        <template v-if="section.id==='folders'||section.id==='drives'">
          <div v-for="path in section.id==='folders'?favorites:drives" :key="path" class="tile" :title="path"
            :data-ctp-path="path" :data-ctp-dest="path" :draggable="section.id==='folders'"
            @dragstart="start($event,path,true)" @dragover.prevent @drop.prevent="drop($event,path,section.id==='folders')"
            @auxclick.middle.prevent="emit('openTab',path)">
            <button class="entry" @click="emit('select',path)">
              <AppIcon :name="section.id==='folders'?'folder':'archive'" :size="32"/>
              <span>{{label(path)}}
                <template v-if="section.id==='drives' && spaces[path]?.total">
                  <progress :value="spaces[path].total-spaces[path].free" :max="spaces[path].total"/>
                  <small>可用 {{formatSize(spaces[path].free)}}，共 {{formatSize(spaces[path].total)}}</small>
                </template>
              </span>
            </button>
            <button v-if="section.id==='folders'" title="取消釘選" @click="togglePin(path)"><AppIcon name="pin" :size="14"/></button>
          </div>
          <p v-if="section.id==='folders' && !favorites.length">在資料夾按右鍵加入快速存取。</p>
        </template>
        <template v-else-if="section.id==='tags'">
          <button v-for="tag in frequent" :key="tag.id" class="entry" @auxclick.middle.prevent="emit('tagTab',tag.id)"
            @click="emit('filter',{tags:singleTag(tag.id),search:'',frequent:false})"><AppIcon name="tag"/><span>{{tag.name}}</span></button>
          <p v-if="!frequent.length">此處顯示已釘選和常用的標籤。</p>
        </template>
        <template v-else>
          <button v-for="filter in savedTagFilters()" :key="filter.name" class="entry" @click="emit('filter',filter)">
            <AppIcon name="bookmark"/><span>{{filter.name}}</span>
          </button>
          <p v-if="!savedTagFilters().length">可在標籤側欄儲存篩選。</p>
        </template>
      </div>
    </section>
  </div>
</template>
<style scoped>
.home { position:relative; overflow:auto; padding:12px 20px; font-size: clamp(12px, .8125rem, 19px); }
section { padding-bottom:15px; border-bottom:1px solid var(--line-default); }
details { display:block; width:max-content; max-width:100%; margin-left:auto; }
summary { color:var(--content-secondary); cursor:pointer; }
header,.tile,button,.config { display:flex; align-items:center; gap:8px; }
header { margin:8px 0; }
button { font:inherit; background:transparent; color:inherit; border-radius:6px; padding:7px; }
header button { font-size:clamp(13px, .875rem, 20px); font-weight:600; }
button:disabled { opacity:.4; }
button[aria-expanded="true"] :deep(svg) { transform:rotate(90deg); }
.tiles { display:grid; grid-template-columns:repeat(auto-fill,minmax(min(248px,100%),1fr)); gap:8px; }
.entry { flex:1; min-width:0; text-align:left; padding:11px; gap:14px; }
.entry :deep(svg) { color:var(--accent); }
.entry span { overflow:hidden; white-space:nowrap; text-overflow:ellipsis; flex:1; }
progress { display:block; height:10px; width:100%; margin:4px 0; accent-color:var(--accent); }
p,small { color:var(--content-secondary); }
p { grid-column:1/-1; margin:5px 16px; }
.config label { flex:1; }
.pin-import { border-top:1px solid var(--line-default); margin-top:6px; padding-top:6px; }
.pin-import button { width:100%; color:var(--accent); }
button:hover:not(:disabled) { background:var(--surface-hover); }
</style>
