<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { useItemTypes } from '../composables/useItemTypes';
import { useToast } from '../composables/useToast';
import { boundType, loadSettings, previewRules, saveRules, ruleChoice, type FolderPlan, type FolderRuleSettings } from './scanPlan';

const props = defineProps<{ path: string }>();
const emit = defineEmits<{ (e: 'close'): void; (e: 'applied'): void }>();
const { itemTypes, load } = useItemTypes();
const { show, confirm } = useToast();
const settings = ref<FolderRuleSettings | null>(null);
const presetId = ref<number | null>(null);
const recursive = ref(false);
const existing = ref(true);
const clear = ref(false);
const preview = ref<FolderPlan | null>(null);
const busy = ref(false);
const problem = ref('');
const pending = ref(false);
const page = ref(0);
const pageSize = 50;
const selected = computed(() => presetId.value === null
  ? boundType(itemTypes.value, settings.value?.inherited)
  : itemTypes.value.find(t => t.id === presetId.value));
const hasRules = computed(() => !!selected.value?.tagRules.length);
const choice = computed(() => ruleChoice(props.path, presetId.value, recursive.value, existing.value, clear.value, hasRules.value));
const inheritedMissing = computed(() => presetId.value === null && !!settings.value?.inherited && !selected.value);
const unavailable = computed(() => busy.value || pending.value || !settings.value || presetId.value === -1 || inheritedMissing.value);
const changes = computed(() => preview.value?.changes.slice(page.value * pageSize, (page.value + 1) * pageSize) ?? []);

watch(() => props.path, async (path, _, onCleanup) => {
  let current = true;
  onCleanup(() => { current = false; });
  pending.value = true;
  settings.value = null;
  problem.value = '';
  try {
    const [value] = await Promise.all([loadSettings(path), load(true)]);
    if (!current) return;
    settings.value = value;
    const local = value.local;
    presetId.value = !local ? null : local.presetTypeId && !boundType(itemTypes.value, local) ? -1 : local.presetTypeId;
    recursive.value = local?.applyToSubfolders ?? false;
    existing.value = true;
    clear.value = false;
  } catch (e) {
    if (current) problem.value = String(e);
  } finally {
    if (current) pending.value = false;
  }
}, { immediate: true });

watch([presetId, existing], () => { clear.value = false; });
watch(choice, () => {
  preview.value = null;
  page.value = 0;
  if (settings.value) problem.value = '';
});

async function submit(previewOnly: boolean) {
  if (unavailable.value) return;
  const input = choice.value;
  problem.value = '';
  busy.value = true;
  try {
    if (previewOnly) {
      preview.value = await previewRules(input);
      page.value = 0;
      return;
    }
    if (input.clear) {
      const scope = input.recursive || input.presetId === null ? '含沿用規則的子資料夾' : '僅此資料夾';
      if (!await confirm(`即將清除符合副檔名範圍的所有檔案標籤，再套用規則。沒有命中規則的檔案也會被清空。\n${input.path}（${scope}）`, {
        confirmLabel: '清除並套用', cancelLabel: '取消',
      })) return;
    }
    const result = await saveRules(input, preview.value);
    show(`已儲存資料夾規則，更新 ${result.changes.length} 個檔案`, 'success');
    emit('applied');
    emit('close');
  } catch (error) {
    problem.value = String(error);
    if (!previewOnly && problem.value.includes('已寫入')) emit('applied');
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Teleport to="body">
    <div class="rules-backdrop" @click.self="!busy && emit('close')" @keydown.esc.stop="!busy && emit('close')">
      <section class="workbench-modal folder-rules" role="dialog" aria-label="設定資料夾規則" aria-modal="true">
        <header>
          <h2>資料夾規則</h2>
          <div class="rule-path" :title="path">{{ path }}</div>
        </header>
        <div v-if="pending" class="hint">正在載入規則集…</div>
        <fieldset v-else-if="settings" :disabled="busy">
          <label>預設標籤規則集
            <select v-model="presetId" autofocus>
              <option :value="null">{{ settings.parent ? '沿用上層規則' : '未指定（允許繼承）' }}</option>
              <option :value="0">停用此資料夾及子資料夾的繼承</option>
              <option v-if="presetId === -1" :value="-1" disabled>{{ settings.local?.presetDisplayName }}（本機缺少此規則集）</option>
              <option v-for="t in itemTypes" :key="t.id" :value="t.id">{{ t.icon }} {{ t.displayName }}</option>
            </select>
          </label>
          <div v-if="inheritedMissing || presetId === -1" class="warning">原本的規則集已刪除或尚未移轉，請重新指定。</div>
          <div v-if="presetId === null && settings.parent" class="hint">
            繼承自 {{ settings.parent }} · {{ selected?.displayName ?? settings.inherited?.presetDisplayName }}
          </div>
          <template v-if="selected">
            <div class="hint">{{ selected.tagRules.length }} 條規則 · {{ selected.extensions.join('、') || '所有副檔名' }}</div>
            <label v-if="presetId !== null"><input v-model="recursive" type="checkbox">包含子資料夾</label>
            <div v-if="presetId === null || recursive" class="hint">子資料夾若已指定其他規則或停用繼承，會略過該分支。</div>
            <template v-if="hasRules">
              <label><input v-model="existing" type="checkbox">立即套用至既有檔案</label>
              <label><input v-model="clear" type="checkbox" :disabled="!existing">套用前清除所有標籤</label>
              <div :class="clear ? 'warning' : 'hint'">
                {{ clear ? '符合副檔名範圍的檔案會清除所有標籤，包含手動貼上的標籤。' : existing ? '只補上缺少的標籤，保留其他標籤。' : '既有檔案維持原樣，只處理日後新增的檔案。' }}
              </div>
            </template>
            <div v-else class="hint">此規則集沒有規則，可在設定中新增。</div>
          </template>
          <div v-else-if="!itemTypes.length" class="hint">請先到「標籤 → 標籤規則」新增規則集。</div>
          <div v-if="preview" class="plan" aria-live="polite">
            <strong>預覽 · {{ preview.folders }} 個資料夾，{{ preview.files }} 個符合範圍，{{ preview.changes.length }} 個有變更</strong>
            <div v-for="change in changes" :key="change.path" class="change">
              <div>{{ change.path }}</div>
              <div v-if="change.added.length" class="add">新增 {{ change.added.join('、') }}</div>
              <div v-if="change.removed.length" class="warning">移除 {{ change.removed.join('、') }}</div>
            </div>
            <div v-if="preview.changes.length > pageSize" class="pages">
              <button :disabled="!page" @click="page--">上一頁</button>
              {{ page + 1 }} / {{ Math.ceil(preview.changes.length / pageSize) }}
              <button :disabled="(page + 1) * pageSize >= preview.changes.length" @click="page++">下一頁</button>
            </div>
          </div>
        </fieldset>
        <div v-if="problem" role="alert" class="warning">{{ problem }}</div>
        <footer>
          <button :disabled="unavailable || !hasRules" @click="submit(true)">預覽</button>
          <button :disabled="busy" @click="emit('close')">取消</button>
          <button class="primary" :disabled="unavailable" @click="submit(false)">{{ busy ? '處理中…' : '儲存' }}</button>
        </footer>
      </section>
    </div>
  </Teleport>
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
h2 { margin: 0 0 6px; font-size: 1.1rem; }
fieldset { padding: 0; margin: 0; border: 0; min-width: 0; display: grid; gap: 12px; }
.rule-path, .hint { color: var(--content-secondary); font-size: 0.8rem; }
label { display: flex; align-items: center; gap: 10px; }
button, select {
  border: 1px solid var(--line-default);
  color: var(--content-primary);
  background: var(--surface-input);
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  cursor: pointer;
}
select { flex: 1; min-width: 0; }
.warning { color: var(--color-danger); }
.add { color: var(--accent); }
.plan { max-height: 35vh; overflow: auto; padding: 12px; background: var(--surface-raised); }
.change { padding: 8px 0; border-bottom: 1px solid var(--line-subtle); }
footer, .pages { display: flex; gap: 8px; justify-content: flex-end; align-items: center; }
.primary { border-color: var(--accent); color: var(--accent); }
button:hover { background: var(--surface-hover); }
button:disabled { cursor: default; opacity: 0.5; }
footer > button:first-child { margin-right: auto; }
</style>
