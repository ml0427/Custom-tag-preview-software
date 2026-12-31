<script setup lang="ts">
import { ref } from 'vue'
import AppIcon from './AppIcon.vue'
import { folderMode, setFolderMode, modeFor, hasTags, hasThumbs } from '../folderPolicy'
import { useToast } from '../composables/useToast'
const props = defineProps<{ selectedPath: string | null }>()
const { show, confirm } = useToast()
const box = ref<HTMLDialogElement>()
const tags = ref(false),
  thumbs = ref(false),
  batch = ref(false),
  busy = ref(false)
const path = ref('')
async function open(target = props.selectedPath) {
  if (!target) return
  try {
    const { mode } = await folderMode(target)
    path.value = target
    tags.value = hasTags(mode)
    thumbs.value = hasThumbs(mode)
    batch.value = false
    box.value?.showModal()
  } catch (e) {
    show(String(e), 'error')
  }
}
async function save() {
  busy.value = true
  const folder = path.value,
    recursive = batch.value,
    mode = modeFor(tags.value, thumbs.value)
  box.value?.close()
  try {
    if (recursive && !(await confirm('將標籤、縮圖開關套用至所有子資料夾？已有的開關設定也會更新。'))) return
    await setFolderMode(folder, mode, recursive)
    show('已更新啟用功能', 'success')
  } catch (e) {
    show(String(e), 'error')
  } finally {
    busy.value = false
  }
}
defineExpose({ open })
</script>
<template>
  <button
    class="manage"
    aria-haspopup="dialog"
    :title="selectedPath || undefined"
    :disabled="!selectedPath || busy"
    @click="open()"
  >
    <AppIcon name="adjust" :size="17" />啟用功能管理<AppIcon name="chevron-right" :size="14" />
  </button>
  <Teleport to="body">
    <dialog ref="box" aria-label="啟用功能管理" @keydown.stop>
      <h3>啟用功能管理</h3>
      <p>{{ path }}</p>
      <label><input v-model="tags" type="checkbox" />標籤</label>
      <label><input v-model="thumbs" type="checkbox" />縮圖</label>
      <label class="batch"><input v-model="batch" type="checkbox" />同時套用至所有子資料夾</label>
      <footer>
        <button @click="box?.close()">取消</button><button class="save" @click="save">儲存</button>
      </footer>
    </dialog>
  </Teleport>
</template>
<style scoped>
.manage,
label,
footer {
  display: flex;
  align-items: center;
  gap: 10px;
}
.manage {
  font-size: var(--sidebar-action-font-size);
  border-top: 1px solid var(--line-default);
  padding: 14px 16px;
  width: 100%;
}
.manage svg:last-child {
  margin-left: auto;
}
dialog {
  margin: auto;
  padding: 22px;
  color: var(--content-primary);
  background: var(--surface-canvas);
  border: 1px solid var(--border-strong);
  border-radius: 10px;
  width: min(375px, 92vw);
}
dialog::backdrop {
  background: var(--bg-overlay-strong);
}
p {
  overflow-wrap: anywhere;
  color: var(--content-secondary);
  margin: 10px 0;
}
label {
  padding: 10px 0;
  cursor: pointer;
}
.batch {
  border-top: 1px solid var(--line-default);
  margin-top: 6px;
}
input {
  accent-color: var(--accent);
}
footer {
  justify-content: flex-end;
  margin-top: 16px;
}
button {
  background: transparent;
  border: none;
  cursor: pointer;
  padding: 7px 12px;
  color: inherit;
  font: inherit;
}
button:hover {
  background: var(--surface-hover);
}
.save {
  color: var(--accent);
  background: var(--accent-bg-subtle);
}
</style>
