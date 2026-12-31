<script setup lang="ts">
import { computed, ref, watch, nextTick } from 'vue'
import { useItemTypes } from '../composables/useItemTypes'
import { useToast } from '../composables/useToast'
import { folderMode, hasTags, hasThumbs, modeFor, setFolderMode } from '../folderPolicy'
import { loadSettings, previewRules, saveRules, type FolderPlan, type FolderRuleChoice } from './scanPlan'
import RuleManager from './RuleManager.vue'
import AppIcon from './AppIcon.vue'

const props = defineProps<{ path: string; paths?: string[] }>()
const emit = defineEmits<{ (e: 'close' | 'applied'): void }>()
const { itemTypes, load } = useItemTypes()
const { show, confirm } = useToast()
const manual = computed(() => !!props.paths?.length)
const title = computed(() => (manual.value ? '從名稱解析標籤' : '資料夾標籤套用規則設定'))
const ids = ref<number[]>([]),
  missing = ref<string[]>([]),
  excluded = ref<string[]>([])
const recursive = ref(false),
  existing = ref(false),
  clear = ref(false),
  files = ref(true),
  folders = ref(false)
const enableTags = ref(false),
  enableThumbs = ref(false)
const pending = ref(true),
  busy = ref(false),
  manage = ref(false),
  problem = ref('')
const preview = ref<FolderPlan | null>(null),
  page = ref(0)
const changes = computed(() => preview.value?.changes.slice(page.value * 50, page.value * 50 + 50))
const run = computed(() => manual.value || (existing.value && ids.value.length > 0))
const blocked = computed(
  () =>
    pending.value ||
    busy.value ||
    (manual.value && !ids.value.length) ||
    (!manual.value && ids.value.length > 0 && !files.value && !folders.value),
)
const choice = computed<FolderRuleChoice>(() => ({
  path: props.path,
  paths: props.paths,
  presetIds: [...ids.value],
  presetId: null,
  files: manual.value || files.value,
  folders: manual.value || folders.value,
  recursive: !manual.value && recursive.value && !!ids.value.length,
  existing: run.value,
  clear: run.value && clear.value,
}))
function reset() {
  preview.value = null
  excluded.value = []
  page.value = 0
  clearProblem()
}
function clearProblem() {
  if (!pending.value) problem.value = ''
}
watch(choice, reset, { deep: true })
watch(existing, (on) => {
  if (!on && !manual.value) clear.value = false
})
watch(
  () => [props.path, props.paths] as const,
  async (_new, _old, cleanup) => {
    let live = true
    cleanup(() => {
      live = false
    })
    pending.value = true
    problem.value = ''
    ids.value = []
    missing.value = []
    files.value = true
    folders.value =
      recursive.value =
      existing.value =
      clear.value =
      enableTags.value =
      enableThumbs.value =
        false
    try {
      const [settings] = await Promise.all([manual.value ? null : loadSettings(props.path), load(true)])
      if (!live) return
      const p = settings?.local
      if (p) {
        files.value = !p.independent || p.applyToFiles
        folders.value = !!p.folders
        for (const b of [p, ...(p.additional ?? [])]) {
          if (itemTypes.value.some((t) => t.id === b.presetTypeId && t.name === b.presetName))
            ids.value.push(b.presetTypeId)
          else missing.value.push(b.presetDisplayName)
        }
      }
      pending.value = false
    } catch (e) {
      if (live) problem.value = String(e)
    }
  },
  { immediate: true },
)
async function reload() {
  manage.value = false
  reset()
  try {
    await load(true)
    ids.value = ids.value.filter((id) => itemTypes.value.some((t) => t.id === id))
  } catch (e) {
    problem.value = String(e)
  }
}
async function reapply() {
  existing.value = true
  await nextTick()
  await submit()
}
async function submit() {
  if (blocked.value) return
  busy.value = true
  problem.value = ''
  const input = choice.value
  try {
    if (run.value && !preview.value) {
      preview.value = await previewRules(input)
      return
    }
    if (input.clear && !(await confirm('覆蓋勾選項目的現有標籤？沒有解析結果的項目會保留原標籤。'))) return
    if (missing.value.length && !(await confirm('儲存後將解除找不到的規則集，保留已有標籤。確定繼續？')))
      return
    const result = await saveRules({ ...input, excluded: excluded.value }, preview.value)
    emit('applied')
    if (!manual.value && (enableTags.value || enableThumbs.value)) {
      try {
        const { mode } = await folderMode(input.path)
        await setFolderMode(
          input.path,
          modeFor(enableTags.value || hasTags(mode), enableThumbs.value || hasThumbs(mode)),
        )
      } catch (e) {
        show('規則已儲存，功能開關未更新：' + String(e), 'error')
        emit('close')
        return
      }
    }
    show((manual.value ? '已套用' : '已儲存規則') + '，更新 ' + result.changes.length + ' 個項目', 'success')
    emit('close')
  } catch (e) {
    preview.value = null
    excluded.value = []
    page.value = 0
    problem.value = String(e)
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <Teleport to="body">
    <div
      v-show="!manage"
      class="rules-backdrop"
      @click.self="!busy && emit('close')"
      @keydown.esc.stop="!busy && emit('close')"
    >
      <section class="workbench-modal folder-rules" role="dialog" aria-modal="true" :aria-label="title">
        <header>
          <h2>{{ title }}</h2>
          <div class="rule-path">{{ manual ? '已選取 ' + paths?.length + ' 個項目' : path }}</div>
        </header>
        <fieldset :disabled="busy || pending">
          <div class="heading">
            <strong>{{ manual ? '解析規則集' : '綁定規則集' }}</strong>
            <button @click="manage = true"><AppIcon name="settings" :size="14" /> 管理規則集</button>
          </div>
          <div v-if="missing.length" class="warning">
            找不到規則集「{{ missing.join('、') }}」，請重新選擇。
          </div>
          <div class="sets">
            <label v-for="t in itemTypes" :key="t.id"
              ><input type="checkbox" v-model="ids" :value="t.id" />{{ t.displayName }}
              <span class="hint"
                >{{ t.extensions.join('、') || '所有副檔名' }} · {{ t.tagRules.length }} 條規則</span
              >
            </label>
          </div>
          <template v-if="!manual">
            <div class="row">
              <strong>套用對象</strong><label><input type="checkbox" v-model="files" />檔案</label
              ><label><input type="checkbox" v-model="folders" />資料夾名稱</label>
            </div>
            <label
              ><input
                type="checkbox"
                v-model="recursive"
                :disabled="!ids.length"
              />同時將勾選的規則集加入所有子資料夾</label
            >
            <div class="row">
              <strong>一併啟用</strong><label><input type="checkbox" v-model="enableTags" />標籤</label
              ><label><input type="checkbox" v-model="enableThumbs" />縮圖</label>
            </div>
            <label
              ><input type="checkbox" v-model="existing" :disabled="!ids.length" />立即解析現有項目</label
            >
          </template>
          <template v-if="run">
            <div class="row">
              <label><input type="radio" v-model="clear" :value="false" />新增標籤</label
              ><label><input type="radio" v-model="clear" :value="true" />覆蓋所有標籤</label>
            </div>
            <div class="hint">重複標籤與無解析結果的項目會略過。</div>
          </template>
          <div v-if="preview" class="plan" aria-live="polite">
            <strong
              >共 {{ preview.files }} 個項目，將更新 {{ preview.changes.length - excluded.length }} 個</strong
            >
            <div v-for="change in changes" :key="change.path" class="change">
              <label
                ><input
                  type="checkbox"
                  :checked="!excluded.includes(change.path)"
                  @change="
                    excluded = excluded.includes(change.path)
                      ? excluded.filter((p) => p !== change.path)
                      : [...excluded, change.path]
                  "
                />{{ change.path }}</label
              >
              <div v-if="change.added.length" class="add">新增 {{ change.added.join('、') }}</div>
              <div v-if="change.removed.length" class="warning">移除 {{ change.removed.join('、') }}</div>
            </div>
            <div v-if="preview.changes.length > 50" class="pages">
              <button :disabled="!page" @click="page--">上一頁</button>{{ page + 1 }} /
              {{ Math.ceil(preview.changes.length / 50)
              }}<button :disabled="(page + 1) * 50 >= preview.changes.length" @click="page++">下一頁</button>
            </div>
          </div>
        </fieldset>
        <div class="warning" role="alert" v-if="problem">{{ problem }}</div>
        <footer>
          <button @click="emit('close')" :disabled="busy">取消</button>
          <button v-if="!manual && !existing && ids.length" :disabled="blocked" @click="reapply">
            重新解析現有項目…
          </button>
          <button class="primary" :disabled="blocked" @click="submit">
            {{ busy ? '處理中…' : run && !preview ? '預覽' : manual ? '套用標籤' : '儲存' }}
          </button>
        </footer>
      </section>
    </div>
  </Teleport>
  <RuleManager v-if="manage" @close="reload" @categorySaved="reset" />
</template>
<style scoped>
.rules-backdrop {
  position: fixed;
  inset: 0;
  z-index: 2600;
  background: var(--bg-overlay-strong);
  display: grid;
  place-items: center;
}
.folder-rules {
  display: flex;
  flex-direction: column;
  overflow: auto;
  gap: 16px;
  width: min(540px, 92vw);
  max-height: 90vh;
  padding: 22px;
  background: var(--surface-panel);
  color: var(--content-primary);
  border: 1px solid var(--line-default);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-popover);
  font-size: 0.88rem;
  overflow-wrap: anywhere;
}
h2 {
  margin: 0 0 6px;
  font-size: 1.1rem;
}
fieldset {
  padding: 0;
  margin: 0;
  border: 0;
  min-width: 0;
  display: grid;
  gap: 12px;
}
.rule-path,
.hint {
  color: var(--content-secondary);
  font-size: 0.8rem;
}
label {
  display: flex;
  align-items: center;
  gap: 10px;
}
button,
select {
  border: 1px solid var(--line-default);
  color: var(--content-primary);
  background: var(--surface-input);
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  cursor: pointer;
}
select {
  flex: 1;
  min-width: 0;
}
.warning {
  color: var(--color-danger);
}
.add {
  color: var(--accent);
}
.plan {
  max-height: 35vh;
  overflow: auto;
  padding: 12px;
  background: var(--surface-raised);
}
.change {
  padding: 8px 0;
  border-bottom: 1px solid var(--line-subtle);
}
footer,
.pages {
  display: flex;
  gap: 8px;
  justify-content: flex-end;
  align-items: center;
}
.primary {
  border-color: var(--accent);
  color: var(--accent);
}
button:hover {
  background: var(--surface-hover);
}
button:disabled {
  cursor: default;
  opacity: 0.5;
}

.row,
.heading {
  display: flex;
  gap: 16px;
  align-items: center;
  flex-wrap: wrap;
}
.heading button {
  display: flex;
  align-items: center;
  gap: 6px;
}
footer > button:first-child {
  margin-right: auto;
}
.heading,
.sets label {
  justify-content: space-between;
}
.sets {
  max-height: 24vh;
  overflow: auto;
}
.sets label {
  padding: 8px 4px;
  border-bottom: 1px solid var(--line-subtle);
}
.sets span {
  margin-left: auto;
}
input {
  accent-color: var(--accent);
}
.pages {
  position: sticky;
  bottom: 0;
  background: var(--surface-panel);
}
</style>
