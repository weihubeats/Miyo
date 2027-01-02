<script setup lang="ts">
import { computed } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import { useLifecycleEditor } from '@/domains/integration/composables/useLifecycleEditor'
import type { Scenario } from '@/types/miyoApi.d'

const props = defineProps<{ scenario: Scenario | null }>()
const emit = defineEmits<{ (e: 'edit'): void }>()
const t = useLocaleStore().t
const scenarioRef = computed(() => props.scenario)

const {
  lifecycleTab,
  lifecycleText,
  lifecycleError,
  lifecycleJson,
  applyLifecycleText,
  dsIndex,
  dsCurrent,
  addDataSet,
  removeDataSet,
  dsName,
  dsKind,
  dsKindOptions,
  setDsKind,
  dsRows,
  addRow,
  removeRow,
  rowEntries,
  rowSetKey,
  rowSetValue,
  rowRemoveKey,
  rowAddKey,
  dsText,
} = useLifecycleEditor({ scenario: scenarioRef, t })

const teardownEnabled = computed({
  get: () => scenarioRef.value?.teardown_enabled ?? false,
  set: (value: boolean) => {
    if (scenarioRef.value) scenarioRef.value.teardown_enabled = value
  },
})

function addRunVar(): void {
  const sc = scenarioRef.value
  if (!sc) return
  sc.variables = [...(sc.variables ?? []), { name: '', value: '' }]
  emit('edit')
}

function removeRunVar(index: number): void {
  const sc = scenarioRef.value
  if (!sc?.variables) return
  sc.variables = sc.variables.filter((_, i) => i !== index)
  emit('edit')
}

function onAddDataSet(): void {
  addDataSet()
  emit('edit')
}
function onRemoveDataSet(): void {
  removeDataSet()
  emit('edit')
}
function onSetDsKind(value: string | number): void {
  setDsKind(value)
  emit('edit')
}
function onAddRow(): void {
  addRow()
  emit('edit')
}
function onRemoveRow(i: number): void {
  removeRow(i)
  emit('edit')
}
function onRowRemoveKey(row: Record<string, unknown>, key: string): void {
  rowRemoveKey(row, key)
  emit('edit')
}
function onRowAddKey(row: Record<string, unknown>): void {
  rowAddKey(row)
  emit('edit')
}
function onApplyLifecycleText(): void {
  if (applyLifecycleText()) emit('edit')
}
function onReloadLifecycleText(): void {
  lifecycleText.value = lifecycleJson()
  emit('edit')
}
</script>

<template>
  <div class="wf-lifecycle">
    <div class="wf-ctrl-head">
      <CustomSelect
        :model-value="lifecycleTab"
        :options="[
          { value: 'setup', label: t('integration.lifecycleSetup') },
          { value: 'teardown', label: t('integration.lifecycleTeardown') },
          { value: 'datasets', label: t('integration.lifecycleDatasets') },
          { value: 'variables', label: t('integration.lifecycleRunVars') },
        ]"
        size="sm"
        :pop-min-width="130"
        @update:model-value="(v) => (lifecycleTab = String(v ?? 'setup') as 'setup' | 'teardown' | 'datasets' | 'variables')"
      />
      <label
        v-if="lifecycleTab !== 'datasets' && lifecycleTab !== 'variables' && scenario"
        class="wf-ctrl-check"
      >
        <input v-model="teardownEnabled" type="checkbox" />
        <span>{{ t('integration.lifecycleAutoClean') }}</span>
      </label>
    </div>

    <!-- 数据集结构化编辑 -->
    <template v-if="lifecycleTab === 'datasets'">
      <p class="wf-ctrl-hint">{{ t('integration.dsHint') }}</p>
      <div class="wf-ds-list">
        <button
          v-for="(ds, i) in scenario?.data_sets ?? []"
          :key="ds.id"
          type="button"
          class="wf-ds-chip"
          :class="{ active: i === dsIndex }"
          @click="dsIndex = i"
        >
          {{ ds.name || `#${i + 1}` }}
        </button>
        <button type="button" class="miyo-btn miyo-btn-sm" @click="onAddDataSet">
          <Icon name="plus" :size="12" /> {{ t('integration.dsAdd') }}
        </button>
        <IconButton
          v-if="scenario?.data_sets?.length"
          name="trash"
          :size="13"
          :title="t('common.delete')"
          @click="onRemoveDataSet"
        />
      </div>
      <template v-if="dsCurrent">
        <div class="wf-rule-row mt-3">
          <input
            v-model="dsName"
            class="miyo-input wf-rule-name"
            type="text"
            :placeholder="t('integration.dsNamePh')"
            spellcheck="false"
          />
          <CustomSelect
            class="wf-ctrl-src"
            :model-value="dsKind"
            :options="dsKindOptions"
            size="sm"
            :pop-min-width="120"
            @update:model-value="onSetDsKind"
          />
        </div>

        <!-- inline：行表格（键值对编辑） -->
        <div v-if="dsKind === 'inline'" class="wf-ds-rows">
          <div
            v-for="(row, ri) in dsRows"
            :key="ri"
            class="wf-ds-row"
          >
            <div class="flex flex-col gap-1">
              <div
                v-for="[k, v] in rowEntries(row)"
                :key="k"
                class="flex items-center gap-1.5"
              >
                <input
                  class="miyo-input wf-ds-key"
                  :value="k"
                  type="text"
                  spellcheck="false"
                  :placeholder="t('integration.dsKeyPh')"
                  @change="rowSetKey(row, k, ($event.target as HTMLInputElement).value)"
                />
                <input
                  class="miyo-input wf-ds-val"
                  :value="v"
                  type="text"
                  spellcheck="false"
                  @input="rowSetValue(row, k, ($event.target as HTMLInputElement).value)"
                />
                <IconButton
                  name="trash"
                  :size="12"
                  :title="t('common.delete')"
                  @click="onRowRemoveKey(row, k)"
                />
              </div>
            </div>
            <div class="flex items-center gap-1">
              <IconButton name="plus" :size="12" :title="t('integration.dsAddKey')" @click="onRowAddKey(row)" />
              <IconButton name="trash" :size="12" :title="t('integration.dsRemoveRow')" @click="onRemoveRow(ri)" />
            </div>
          </div>
          <button type="button" class="miyo-btn miyo-btn-sm" @click="onAddRow">
            <Icon name="plus" :size="12" /> {{ t('integration.dsAddRow') }}
          </button>
        </div>

        <!-- json / csv：文本域 -->
        <textarea
          v-else-if="dsKind !== 'environment'"
          v-model="dsText"
          class="miyo-input wf-lifecycle-json"
          rows="8"
          spellcheck="false"
          :placeholder="dsKind === 'json' ? t('integration.dsJsonPh') : t('integration.dsCsvPh')"
        />
        <p v-else class="wf-ctrl-hint">{{ t('integration.dsEnvHint') }}</p>
      </template>
    </template>

    <template v-else-if="lifecycleTab === 'variables'">
      <p class="wf-ctrl-hint">{{ t('integration.runVarsHint') }}</p>
      <div
        v-for="(v, i) in scenario?.variables ?? []"
        :key="i"
        class="wf-rule-row"
      >
        <input
          v-model="v.name"
          class="miyo-input wf-rule-name"
          type="text"
          spellcheck="false"
          :placeholder="t('integration.runVarsNamePh')"
        />
        <input
          v-model="v.value"
          class="miyo-input"
          type="text"
          spellcheck="false"
          :placeholder="t('integration.runVarsValuePh')"
        />
        <IconButton
          name="trash"
          :size="13"
          :title="t('common.delete')"
          @click="removeRunVar(i)"
        />
      </div>
      <button type="button" class="miyo-btn miyo-btn-sm" @click="addRunVar">
        <Icon name="plus" :size="12" /> {{ t('integration.runVarsAdd') }}
      </button>
    </template>

    <!-- setup / teardown：JSON 编辑（保存走既有链路） -->
    <template v-else>
      <p class="wf-ctrl-hint">{{ t('integration.lifecycleHint') }}</p>
      <textarea
        v-model="lifecycleText"
        class="miyo-input wf-lifecycle-json"
        rows="12"
        spellcheck="false"
      />
      <p v-if="lifecycleError" class="wf-lifecycle-error">{{ lifecycleError }}</p>
      <div class="wf-lifecycle-actions">
        <button type="button" class="miyo-btn miyo-btn-sm" @click="onReloadLifecycleText">
          {{ t('integration.lifecycleReload') }}
        </button>
        <button type="button" class="miyo-btn miyo-btn-sm" @click="onApplyLifecycleText">
          {{ t('integration.lifecycleApply') }}
        </button>
      </div>
    </template>
  </div>
</template>

<style scoped>
.wf-lifecycle {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.wf-ctrl-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wf-ctrl-hint {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  line-height: 1.5;
}

.wf-ctrl-src {
  flex: none;
  width: 128px;
}

.wf-ctrl-check {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-1);
  cursor: pointer;
  margin-left: auto;
}

.wf-rule-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.wf-rule-name {
  flex: none;
  width: 110px;
}

.wf-ds-list {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.wf-ds-chip {
  padding: 3px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  font-size: var(--fs-xxs);
  color: var(--text-2);
  background: var(--bg-hover);
}

.wf-ds-chip.active {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-tint);
}

.wf-ds-rows {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.wf-ds-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md, 8px);
}

.wf-ds-key {
  width: 120px;
  font-family: var(--font-mono);
}

.wf-ds-val {
  flex: 1;
}

.wf-lifecycle-json {
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  resize: vertical;
}

.wf-lifecycle-error {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--danger);
}

.wf-lifecycle-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
</style>
