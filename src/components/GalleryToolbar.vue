<script setup lang="ts">
import { useTagVisibility } from '../composables/useTagVisibility'
const showTags = useTagVisibility()
import { canReadPath } from '../folderPolicy'
import { ref, watch, nextTick } from 'vue'
import AppIcon from './AppIcon.vue'
import GalleryOptions from './GalleryOptions.vue'
import type { Location } from '../utils/explorer'
const props = defineProps<{ state: Location; home: boolean; frequentMode: boolean; canBatch: boolean }>()
const emit = defineEmits<{ (e:'command',action:string):void; (e:'update:frequentMode',mode:boolean):void }>()
const readable=ref(false)
watch(()=>props.state.selected.length===1?props.state.selected[0]:null,async(path,_,cleanup)=>{
  readable.value=false
  if(!path)return
  let live=true
  cleanup(()=>{live=false})
  const result=await canReadPath(path)
  if(live)readable.value=result
},{immediate:true})
const actions = [
  ['newFolder','新增','new'],['cut','剪下','cut'],['copy','複製','copy'],['paste','貼上','paste'],
  ['rename','重新命名','rename'],['trash','刪除','trash'],
] as const
const more = [
  ['choose','開啟資料夾…'],['copyPath','複製路徑'],['properties','內容'],['all','全部選取'],
  ['random','隨機開啟'],['undo','復原'],['redo','重做'],['children','套用檢視至子目錄'],['rebuild','重建標籤索引…']
]
const disabled = (id:string) => {
  if (['choose','undo','redo','rebuild'].includes(id)) return false
  if (id === 'children') return !props.state.path
  if (id === 'newFolder' || id === 'paste') return !props.state.path
  if (id === 'random' || id === 'all') return props.home
  if (id === 'trash') return !props.canBatch
  if (['rename','read'].includes(id)) return props.state.selected.length !== 1
  return !props.state.selected.length
}
const menu = ref('')
const viewSlot = ref<HTMLElement>()
async function openView() {
  menu.value = 'view'
  await nextTick()
  viewSlot.value?.querySelector<HTMLButtonElement>('[role=menuitemradio][aria-checked=true]')?.focus()
}
const toggle = (id:string) => { menu.value = menu.value === id ? '' : id }
const run = (id:string) => { menu.value = ''; emit('command',id) }
const sorts = { name: '名稱', date: '修改日期', size: '大小' } as const
</script>
<template>
  <div class="gallery-command-bar" role="toolbar" aria-label="檔案命令" @keydown.esc="menu=''"
    @focusout="!($event.currentTarget as HTMLElement).contains($event.relatedTarget as Node) && (menu='')">
    <button v-for="[id,name,icon] in actions" :key="id" :disabled="disabled(id)" :title="name"
      :class="{secondary:['rename','trash'].includes(id)}" @click="run(id)">
      <AppIcon :name="icon" :size="17"/><span v-if="id==='newFolder'">{{name}}</span>
    </button>
    <button v-if="showTags && !home" title="快速貼標" aria-label="快速貼標" :disabled="!canBatch" @click="run('quickTags')">
      <AppIcon name="tag" :size="17"/><span class="caption">快速貼標</span>
    </button>
    <i/>
    <div class="slot">
      <button :disabled="home" @click="toggle('sort')"><AppIcon name="sort" :size="16"/>排序⌄</button>
      <div v-if="menu==='sort'" class="popup">
        <button v-for="(name,key) in sorts" :key="key" @click="state.view.sortBy=key;state.frequent=false;menu=''">
          {{ !frequentMode && state.view.sortBy===key?'✓ ':'' }}{{name}}
        </button>
        <button @click="state.view.sortDir='asc';state.frequent=false;menu=''">{{state.view.sortDir==='asc'?'✓ ':''}}遞增</button>
        <button @click="state.view.sortDir='desc';state.frequent=false;menu=''">{{state.view.sortDir==='desc'?'✓ ':''}}遞減</button>
      </div>
    </div>
    <div class="slot" ref="viewSlot">
      <button :disabled="home" aria-haspopup="menu" :aria-expanded="menu==='view'" aria-label="檢視"
        @click="toggle('view')" @keydown.down.prevent="openView">
        <AppIcon name="list" :size="16"/>檢視<AppIcon class="down" name="chevron-right" :size="12"/>
      </button>
      <GalleryOptions v-if="menu==='view'" :view="state.view" @close="menu=''"/>
    </div>
    <button title="顯示常用項目" :disabled="home" :aria-pressed="frequentMode" @click="emit('update:frequentMode',!frequentMode)">
      <AppIcon name="star" :size="16"/><span class="caption">常用</span>
    </button>
    <button class="secondary" title="隨機開啟" :disabled="home" @click="run('random')"><AppIcon name="shuffle" :size="17"/></button>
    <div class="slot">
      <button title="更多命令" @click="toggle('more')"><AppIcon name="more"/></button>
      <div v-if="menu==='more'" class="popup">
        <button v-for="[id,name] in actions.slice(4)" :key="id" class="compact" :disabled="disabled(id)" @click="run(id)">{{name}}</button>
        <button v-for="[id,name] in more" :key="id" :disabled="disabled(id)" @click="run(id)">{{name}}</button>
      </div>
    </div>
    <button v-if="readable && !home" class="reader" title="使用漫畫閱讀器開啟" aria-label="使用漫畫閱讀器開啟" @click="run('read')"><AppIcon name="book" :size="20"/></button>
  </div>
</template>
<style scoped>
.reader { margin-left:auto; }
.gallery-command-bar,button { display:flex; align-items:center; }
.gallery-command-bar { border-block:1px solid var(--line-default); gap:5px; padding:5px 12px; font-size: clamp(12px, .8125rem, 16px); }
button { font:inherit; gap:6px; padding:0 9px; height:32px; color:inherit; background:transparent; border-radius:5px; white-space:nowrap; }
button:disabled { opacity:.4; }
i { height:18px; border-left:1px solid var(--line-default); margin:0 5px; }
.slot { position:relative; }
.down { transform:rotate(90deg); }
.popup { position:absolute; top:100%; right:0; z-index:400; padding:5px; max-height:60vh; overflow:auto; min-width:150px; background:var(--surface-raised); border:1px solid var(--line-default); border-radius:7px; box-shadow:var(--shadow-popover); }
.popup button { width:100%; }
.compact { display:none; }
@media (max-width:1040px) { .compact { display:flex; } .secondary,.caption { display:none; } .gallery-command-bar { padding-inline:4px; gap:1px; } button { padding-inline:5px; gap:2px; } }
button:hover:not(:disabled),button[aria-expanded="true"],button[aria-pressed="true"] { background:var(--accent-bg-subtle); }
</style>
