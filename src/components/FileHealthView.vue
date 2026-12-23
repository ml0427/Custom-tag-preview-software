<script setup lang="ts">
import { computed, watch } from 'vue';
import { useExternalChanges } from '../composables/useExternalChanges';
import { relocationLabel } from '../composables/externalDiff';
import AppIcon from './AppIcon.vue';

const props = defineProps<{
  sourcePath: string | null;
}>();

const {
  changes,
  counts,
  isLoading,
  isFixing,
  loadError,
  refresh,
  recheck,
  confirmMove,
  importOne,
  removeMissingOne,
  acceptModification,
  dismissOne,
} = useExternalChanges(() => props.sourcePath);

watch(() => props.sourcePath, () => { refresh(); }, { immediate: true });

const relocatedList = computed(() => changes.value.filter(c => c.kind === 'relocated'));
const untrackedList = computed(() => changes.value.filter(c => c.kind === 'untracked'));
const missingList = computed(() => changes.value.filter(c => c.kind === 'missing'));
const modifiedList = computed(() => changes.value.filter(c => c.kind === 'modified'));

const hasAny = computed(() => changes.value.length > 0);
</script>

<template>
  <div class="health-view page-shell">
    <header class="health-header">
      <div>
        <h1 class="page-title">檔案健檢</h1>
        <p class="page-copy">新項目會自動匯入。疑似移動、改名、遺失或內容變更的項目待你確認。</p>
      </div>
    </header>
    <section class="health-section ext-section">
      <header class="section-header">
        <div class="section-title-row">
          <h2 class="section-title">外部更動</h2>
          <span v-if="props.sourcePath" class="section-count">
            移動或改名 {{ counts.relocated }} ・ 未追蹤 {{ counts.untracked }} ・ 找不到 {{ counts.missing }} ・ 已變更 {{ counts.modified }}
          </span>
          <span v-else class="section-count muted">尚未選擇工作目錄</span>
        </div>
        <div class="section-actions">
          <button
            class="ghost-btn"
            :disabled="!props.sourcePath || isLoading || isFixing"
            @click="recheck"
          >重新檢查</button>
        </div>
      </header>

      <div class="section-body">
        <div v-if="!props.sourcePath" class="state-center">
          <p class="state-msg">請從左側選擇工作目錄</p>
        </div>

        <div v-else-if="isLoading" class="state-center">
          <div class="spinner"></div>
          <p>檢查中…</p>
        </div>

        <p v-else-if="loadError" role="alert" class="state-center">檢查失敗，請確認目錄可讀後重新檢查。</p>

        <div v-else-if="!hasAny" class="state-center">
          <div class="state-icon"><AppIcon name="check" :size="28" :stroke-width="2.2" /></div>
          <p class="state-msg">目前沒有待處理的更動</p>
        </div>

        <div v-else class="ext-groups">
          <div v-if="relocatedList.length" class="ext-group">
            <div class="group-title">
              <span class="kind-badge kind-modified">可能移動或改名</span>
              <span class="group-count">{{ relocatedList.length }}</span>
              <span class="group-desc">確認原位置後，標籤、備註與開啟次數會沿用到新位置。</span>
            </div>
            <ul class="change-list">
              <li v-for="change in relocatedList" :key="change.path" class="change-row relocation">
                <strong class="location">新位置：{{ change.path }}</strong>
                <div v-for="original in change.originals" :key="original.id" class="candidate">
                  <div class="change-info">
                    <span class="location">原位置：{{ original.path }}</span>
                    <span class="evidence">
                      疑似{{ relocationLabel(original.path, change.path) }} ·
                      {{ original.verified ? '檔案內容相同' : '僅大小相同，無原始指紋，請自行核對' }}
                    </span>
                  </div>
                  <button class="action-btn primary" :disabled="isFixing" @click="confirmMove(original, change.path)">
                    沿用此紀錄
                  </button>
                </div>
                <div class="change-actions">
                  <button class="action-btn ghost" :disabled="isFixing" @click="importOne(change.path)">視為不同檔案並匯入</button>
                  <button class="action-btn ghost" :disabled="isFixing" @click="dismissOne(change)">略過</button>
                </div>
              </li>
            </ul>
          </div>

          <div v-if="untrackedList.length" class="ext-group">
            <div class="group-title">
              <span class="kind-badge kind-untracked">未追蹤</span>
              <span class="group-count">{{ untrackedList.length }}</span>
              <span class="group-desc">檔案系統有，資料庫尚未追蹤</span>
            </div>
            <ul class="change-list">
              <li v-for="change in untrackedList" :key="change.kind + change.path" class="change-row">
                <div class="change-info">
                  <span class="change-name">{{ change.name }}</span>
                  <span class="change-path">{{ change.path }}</span>
                </div>
                <div class="change-actions">
                  <button class="action-btn primary" :disabled="isFixing" @click="importOne(change.path)">匯入</button>
                  <button class="action-btn ghost" :disabled="isFixing" @click="dismissOne(change)">略過</button>
                </div>
              </li>
            </ul>
          </div>

          <div v-if="missingList.length" class="ext-group">
            <div class="group-title">
              <span class="kind-badge kind-missing">找不到</span>
              <span class="group-count">{{ missingList.length }}</span>
              <span class="group-desc">資料庫有紀錄，磁碟上找不到</span>
            </div>
            <ul class="change-list">
              <li v-for="change in missingList" :key="change.kind + change.path" class="change-row">
                <div class="change-info">
                  <span class="change-name">{{ change.name }}</span>
                  <span class="change-path">{{ change.path }}</span>
                </div>
                <div class="change-actions">
                  <button class="action-btn danger" :disabled="isFixing" @click="removeMissingOne(change.path)">移除紀錄</button>
                  <button class="action-btn ghost" :disabled="isFixing" @click="dismissOne(change)">略過</button>
                </div>
              </li>
            </ul>
          </div>

          <div v-if="modifiedList.length" class="ext-group">
            <div class="group-title">
              <span class="kind-badge kind-modified">已變更</span>
              <span class="group-count">{{ modifiedList.length }}</span>
              <span class="group-desc">磁碟與資料庫的大小或修改時間不一致</span>
            </div>
            <ul class="change-list">
              <li v-for="change in modifiedList" :key="change.kind + change.path" class="change-row">
                <div class="change-info">
                  <span class="change-name">{{ change.name }}</span>
                  <span class="change-path">{{ change.path }}</span>
                </div>
                <div class="change-actions">
                  <button
                    class="action-btn primary"
                    :disabled="isFixing"
                    @click="acceptModification(change.path)"
                    title="只更新這個檔案的資料庫紀錄"
                  >更新此紀錄</button>
                  <button class="action-btn ghost" :disabled="isFixing" @click="dismissOne(change)">略過</button>
                </div>
              </li>
            </ul>
          </div>
        </div>
      </div>
    </section>

  </div>
</template>

<style scoped>
.health-header {
  flex-shrink: 0;
  padding: 16px 24px;
  border-bottom: 1px solid var(--line-default);
}

.page-title {
  margin: 3px 0 2px;
  color: var(--content-primary);
  font-family: var(--font-sans);
  font-size: 21px;
  font-weight: 650;
  letter-spacing: -0.02em;
  line-height: 1.1;
}

.page-copy {
  max-width: 680px;
  margin-top: 6px;
  color: var(--content-secondary);
  font-size: 0.78rem;
  line-height: 1.5;
}

.state-icon {
  width: 58px;
  height: 58px;
  margin-bottom: 12px;
  display: grid;
  place-items: center;
  color: var(--color-success);
  background: color-mix(in srgb, var(--color-success) 10%, transparent);
  border: 1px solid color-mix(in srgb, var(--color-success) 28%, transparent);
  border-radius: var(--radius-lg);
}

.health-view {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  overflow: hidden;
}

.ext-section {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.health-section {
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.section-header {
  padding: 20px 24px 16px;
  border-bottom: 1px solid var(--border-default);
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.section-title-row {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}

.section-title {
  font-size: 1rem;
  font-weight: 600;
  color: var(--text-primary);
  margin: 0;
}

.section-count {
  font-size: 0.8rem;
  color: var(--text-secondary);
  background: var(--bg-overlay-soft);
  padding: 2px 10px;
  border-radius: 20px;
}
.section-count.muted { opacity: 0.6; }

.section-actions {
  display: flex;
  gap: 8px;
  flex-shrink: 0;
}

.ghost-btn {
  background: transparent;
  border: 1px solid var(--border-default);
  color: var(--text-secondary);
  padding: 7px 14px;
  border-radius: 8px;
  font-size: 0.85rem;
  cursor: pointer;
  white-space: nowrap;
  transition: all 0.15s;
}
.ghost-btn:disabled { opacity: 0.4; cursor: not-allowed; }
.ghost-btn:hover:not(:disabled) { color: var(--text-primary); border-color: var(--accent); }

.section-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 24px 20px;
}

.state-center {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  min-height: 160px;
  gap: 10px;
  color: var(--text-secondary);
}
.state-msg { font-size: 0.95rem; }

.spinner {
  width: 28px;
  height: 28px;
  border: 3px solid var(--bg-overlay-strong);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.9s linear infinite;
}
@keyframes spin { to { transform: rotate(360deg); } }

.ext-groups {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.ext-group {
  border: 1px solid var(--border-default);
  border-radius: 10px;
  overflow: hidden;
  background: var(--bg-overlay-soft);
}

.group-title {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-default);
}

.kind-badge {
  font-size: 0.72rem;
  font-weight: 600;
  padding: 2px 9px;
  border-radius: 20px;
  border: 1px solid;
}
.kind-untracked {
  background: var(--accent-bg-subtle);
  color: var(--accent-hover);
  border-color: var(--accent);
}
.kind-missing {
  background: var(--color-danger-bg-subtle);
  color: var(--color-danger);
  border-color: var(--color-danger);
}
.kind-modified {
  background: var(--accent-bg-subtle);
  color: var(--accent);
  border-color: var(--accent);
}

.group-count {
  font-size: 0.78rem;
  color: var(--text-secondary);
  font-weight: 600;
}

.group-desc {
  font-size: 0.78rem;
  color: var(--text-secondary);
  opacity: 0.75;
}

.change-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
}

.change-row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface, transparent);
}
.change-row:last-child { border-bottom: none; }

.relocation {
  flex-direction: column;
  align-items: stretch;
  font-size: 0.86rem;
}

.candidate {
  display: flex;
  align-items: center;
  gap: 12px;
  padding-left: 12px;
  border-left: 2px solid var(--accent);
}

.location { overflow-wrap: anywhere; }
.evidence { color: var(--text-secondary); font-size: 0.8rem; }

.change-info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.change-name {
  font-size: 0.88rem;
  color: var(--text-primary);
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.change-path {
  font-size: 0.74rem;
  color: var(--text-secondary);
  font-family: monospace;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.change-actions {
  display: flex;
  gap: 6px;
  flex-shrink: 0;
}

.action-btn {
  font-size: 0.78rem;
  padding: 5px 12px;
  border-radius: 6px;
  cursor: pointer;
  border: 1px solid var(--border-default);
  background: transparent;
  color: var(--text-secondary);
  transition: all 0.15s;
  white-space: nowrap;
}
.action-btn:disabled { opacity: 0.4; cursor: not-allowed; }
.action-btn.ghost:hover:not(:disabled) {
  color: var(--text-primary);
  border-color: var(--accent);
}
.action-btn.primary {
  background: var(--accent-bg-subtle);
  border-color: var(--accent);
  color: var(--accent-hover);
}
.action-btn.primary:hover:not(:disabled) { background: var(--accent-bg-strong); }
.action-btn.danger {
  background: var(--color-danger-bg-subtle);
  border-color: var(--color-danger);
  color: var(--color-danger);
}
.action-btn.danger:hover:not(:disabled) { filter: brightness(1.1); }

.section-body::-webkit-scrollbar { width: 4px; }
.section-body::-webkit-scrollbar-thumb { background: var(--bg-overlay-strong); border-radius: 10px; }
</style>
