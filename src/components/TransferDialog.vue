<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue';
import { control, installRightDrag, job, reportError, request, submitName } from '../composables/useFileOperations';

const name = ref('');
const input = ref<HTMLInputElement>();
const selected = ref<number[]>([]);
const busy = ref(false);
const applyAll = ref(false);
const p = computed(() => job.progress);
const pct = computed(() => p.value?.totalBytes ? Math.floor(100 * p.value.bytes / p.value.totalBytes) : 0);
const matches = computed(() => request.value?.tags?.filter(t => t.name.toLowerCase().includes(name.value.trim().toLowerCase())));
const bytes = (n: number) => n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.round(n / 1024) + ' KB';
let cleanup: () => void;
onMounted(() => { cleanup = installRightDrag(); });
onUnmounted(() => cleanup?.());
watch(() => job.id, () => { applyAll.value = false; });
watch(request, async current => {
  if (!current) return;
  name.value = current.kind === 'folder' ? '新增資料夾' : '';
  selected.value = [];
  await nextTick();
  input.value?.select();
});
async function submit() {
  if (!request.value || busy.value) return;
  busy.value = true;
  try { await submitName(request.value, name.value.trim(), selected.value); }
  catch (e) { reportError(e); }
  finally { busy.value = false; }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="request" class="transfer-layer" @keydown.stop @keydown.esc="request = null">
      <form role="dialog" aria-modal="true" class="transfer" @submit.prevent="submit">
        <h3>{{ request.kind === 'folder' ? '新增資料夾' : request.kind === 'tag' ? '新增並貼上標籤' : '貼上標籤' }}</h3>
        <input ref="input" v-model="name" type="text" :placeholder="request.kind === 'search' ? '搜尋標籤' : '名稱'">
        <div v-if="request.kind === 'search'" class="results">
          <label v-for="tag in matches" :key="tag.id"><input v-model="selected" type="checkbox" :value="tag.id"> {{ tag.name }}</label>
          <span v-if="!matches?.length">沒有符合的標籤</span>
        </div>
        <p v-if="request.kind !== 'folder'">{{ request.kind === 'search' ? selected.length : 1 }} 個標籤 → {{ request.paths.length }} 個項目</p>
        <footer>
          <button type="button" :disabled="busy" @click="request = null">取消</button>
          <button class="primary" :disabled="busy || (request.kind === 'search' ? !selected.length : !name.trim())">確定</button>
        </footer>
      </form>
    </div>
    <button v-if="job.id && job.background" class="transfer-status" @click="job.background = false">傳輸中 {{ pct }}% · 查看</button>
    <div v-else-if="job.id || job.report" class="transfer-layer" @keydown.stop>
      <section class="transfer" role="dialog" aria-modal="true">
        <h3>{{ job.title }}</h3>
        <template v-if="job.report">
          <strong v-if="job.report.cancelled">已取消，完成的項目已保留</strong>
          <p>成功 {{ job.report.completed.length }} 項，略過 {{ job.report.skipped.length }} 項，失敗 {{ job.report.failed.length }} 項，未處理 {{ job.report.pending.length }} 項</p>
          <div class="results">
            <p v-for="entry in job.report.failed" :key="entry.path" class="warning">{{ entry.path }}　{{ entry.error }}</p>
            <p v-for="path in job.report.skipped" :key="path">略過　{{ path }}</p>
            <p v-for="path in job.report.pending" :key="path">未處理　{{ path }}</p>
            <p v-for="entry in job.report.completed" :key="entry.source">完成　{{ entry.source }} → {{ entry.destination }}</p>
          </div>
          <footer><button class="primary" @click="job.report = null">關閉</button></footer>
        </template>
        <template v-else-if="p?.stage === 'conflict'">
          <strong>目的地有同名項目</strong>
          <p>{{ p.source }} → {{ p.destination }}</p>
          <p class="warning">取代會覆寫同名檔案及其整理資料，可能無法復原。</p>
          <label><input v-model="applyAll" type="checkbox"> 套用至其餘所有衝突</label>
          <footer>
            <button @click="control('cancel')">取消傳輸</button>
            <button class="warning" @click="control('replace', applyAll)">取代</button>
            <button @click="control('skip', applyAll)">略過</button>
            <button class="primary" @click="control('keepBoth', applyAll)">兩者都保留</button>
          </footer>
        </template>
        <template v-else>
          <p v-if="!p || p.stage === 'planning'">正在檢查項目…</p>
          <template v-else>
            <strong>{{ p.stage === 'paused' ? '已暫停' : '已傳輸 ' + pct + '%' }}　完成 {{ p.completed }} / {{ p.total }} 項</strong>
            <progress :value="p.bytes" :max="p.totalBytes || 1"></progress>
            <span>{{ bytes(p.bytes) }} / {{ bytes(p.totalBytes) }}　{{ bytes(p.speed) }}/秒　{{ p.eta > 0 ? '約剩 ' + Math.ceil(p.eta) + ' 秒' : '' }}</span>
            <p>{{ p.source }}</p>
            <progress v-if="p.itemTotal" :value="p.itemBytes" :max="p.itemTotal"></progress>
          </template>
          <footer>
            <button @click="job.background = true">背景執行</button>
            <button v-if="p?.stage === 'paused'" @click="control('resume')">繼續</button>
            <button v-else :disabled="!p" @click="control('pause')">暫停</button>
            <button :disabled="!p" @click="control('cancel')">取消傳輸</button>
          </footer>
        </template>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.transfer-layer { position: fixed; inset: 0; z-index: 3000; background: var(--bg-scrim); display: grid; place-items: center; }
.transfer { width: min(490px,95vw); display: grid; grid-template-columns: minmax(0,1fr); gap: 14px; background: var(--bg-elevated); box-shadow: var(--shadow-modal); color: var(--text-primary); padding: 24px; border-radius: 10px; font-size: 14px; overflow-wrap: anywhere; max-height: 95vh; overflow: auto; }
.transfer-status { position: fixed; right: 20px; bottom: 40px; z-index: 50; box-shadow: var(--shadow-popover); }
.results { display: grid; gap: 6px; overflow: auto; max-height: 42vh; }
footer { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
button, input[type="text"] { border: 1px solid var(--border-default); background: var(--bg-input); color: var(--text-primary); border-radius: 5px; padding: 7px 12px; font: inherit; }
button:disabled { opacity: .5; }
button:not(:disabled):hover { background: var(--bg-hover); }
progress { width: 100%; accent-color: var(--accent); }
button.primary, .transfer-status { background: var(--accent); color: var(--text-on-accent); }
button.primary:not(:disabled):hover, .transfer-status:hover { background: var(--accent-hover); }
.warning { color: var(--color-danger); }
</style>
