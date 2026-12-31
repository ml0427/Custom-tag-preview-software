<script setup lang="ts">
import { ref } from 'vue';
import { open } from '@tauri-apps/plugin-dialog';
import { coversAllDrives } from '../utils/indexScope';
import { pathKey } from '../utils/pathKey';
import { useToast } from '../composables/useToast';
import type { IndexStatus } from '../api';

const props = defineProps<{ drives: string[]; folder: string | null; status: IndexStatus }>();
const emit = defineEmits<{ (e: 'close'): void; (e: 'start', paths: string[], full: boolean): void }>();
const roots = ref(props.folder ? [props.folder] : [...props.drives]);
const selected = ref([...roots.value]);
const { show } = useToast();

function start() {
  const paths = [...selected.value];
  emit('start', paths, coversAllDrives(props.folder, props.drives, paths));
}

async function choose() {
  try {
    const path = await open({ directory: true, multiple: false, title: '加入重建範圍' });
    if (!path) return;
    const existing = roots.value.find(root => pathKey(root) === pathKey(path));
    if (!existing) roots.value.push(path);
    const key = existing ?? path;
    if (!selected.value.includes(key)) selected.value.push(key);
  } catch (error) {
    show('無法選取資料夾：' + String(error), 'error');
  }
}
</script>

<template>
  <div class="backdrop" @click.self="emit('close')" @keydown.esc.stop="emit('close')">
    <section role="dialog" aria-modal="true" aria-labelledby="rebuild-title">
      <h2 id="rebuild-title">{{ status === 'damaged' ? '搜尋索引損壞，要重新建立嗎？' : '重建標籤索引' }}</h2>
      <p>只讀取勾選範圍及子目錄中的 .ctp 標籤資料，不解壓、不套用規則，也不修改原始檔案。</p>
      <p v-if="status !== 'ok'">索引尚未完整，搜尋結果可能有遺漏。你也可以稍後從「目錄」重新建立。</p>
      <div class="choices">
        <label v-for="root in roots" :key="root">
          <input v-model="selected" type="checkbox" :value="root" />{{ root }}
        </label>
      </div>
      <button @click="choose">＋ 加入資料夾</button>
      <footer>
        <button @click="emit('close')">取消</button>
        <button class="start" :disabled="!selected.length" @click="start">開始重建</button>
      </footer>
    </section>
  </div>
</template>

<style scoped>
.backdrop { position: fixed; inset: 0; z-index: 1400; display: grid; place-items: center; background: var(--bg-scrim); }
section { width: min(500px, 90vw); max-height: 88vh; overflow: auto; padding: 24px; background: var(--surface-raised); color: var(--content-primary); border: 1px solid var(--line-default); border-radius: var(--radius-lg); box-shadow: var(--shadow-modal); }
h2 { margin: 0 0 10px; font-size: 1.1rem; }
p { margin: 6px 0; color: var(--content-secondary); line-height: 1.65; font-size: 0.85rem; }
.choices { margin: 12px 0; max-height: 34vh; overflow: auto; }
label { display: flex; gap: 10px; align-items: center; padding: 8px 0; overflow-wrap: anywhere; font-size: 0.85rem; }
input { accent-color: var(--accent); }
footer { margin-top: 15px; display: flex; justify-content: flex-end; gap: 10px; }
button { cursor: pointer; border: 1px solid var(--line-default); background: var(--surface-panel); color: inherit; border-radius: var(--radius-sm); padding: 7px 14px; font: inherit; font-size: 0.85rem; }
button:hover { border-color: var(--accent); }
button:disabled { cursor: default; opacity: 0.5; }
.start { background: var(--accent); color: var(--text-on-accent); }
</style>
