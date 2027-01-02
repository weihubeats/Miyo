<script setup lang="ts">
/**
 * ContextPanel：左栏项目上下文（接口 / 业务流程 / 依赖与覆盖率入口）。
 * 搜索 + 分组折叠 + 分批展示，接口量大时不阻塞首屏。
 */
import { computed, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { useAiTestStore } from '@/domains/agent/stores/aiTest'
import { methodBadgeTone } from '@/utils/methodTone'
import { fuzzyScore } from '@/utils/fuzzyMatch'
import Icon from '@/components/ui/Icon.vue'

const emit = defineEmits<{ close: [] }>()
const t = useLocaleStore().t
const ai = useAiTestStore()

const query = ref('')
const endpointsOpen = ref(true)
const scenariosOpen = ref(true)
const ENDPOINT_PAGE = 80
const SCENARIO_PAGE = 60
const endpointLimit = ref(ENDPOINT_PAGE)
const scenarioLimit = ref(SCENARIO_PAGE)

const filteredEndpoints = computed(() => {
  const q = query.value.trim()
  if (!q) return ai.endpoints
  return ai.endpoints.filter((ep) => fuzzyScore(`${ep.method} ${ep.name} ${ep.path}`, q) != null)
})
const filteredScenarios = computed(() => {
  const q = query.value.trim()
  if (!q) return ai.scenarios
  return ai.scenarios.filter((sc) => fuzzyScore(sc.name, q) != null)
})
const visibleEndpoints = computed(() => filteredEndpoints.value.slice(0, endpointLimit.value))
const visibleScenarios = computed(() => filteredScenarios.value.slice(0, scenarioLimit.value))
const hiddenEndpoints = computed(() =>
  Math.max(0, filteredEndpoints.value.length - visibleEndpoints.value.length),
)
const hiddenScenarios = computed(() =>
  Math.max(0, filteredScenarios.value.length - visibleScenarios.value.length),
)
watch(query, () => {
  endpointLimit.value = ENDPOINT_PAGE
  scenarioLimit.value = SCENARIO_PAGE
})

const hasProjectContext = computed(() => !!ai.projectId)
const hasAnyMatch = computed(
  () => filteredEndpoints.value.length > 0 || filteredScenarios.value.length > 0,
)

function askCases(endpointId: string, name: string): void {
  void ai.askCases(endpointId, name)
}

function runScenario(id: string): void {
  const sc = ai.scenarios.find((s) => s.id === id)
  if (sc) ai.runSavedScenario(sc)
}
</script>

<template>
  <aside class="ctx-panel">
    <header class="ctx-head">
      <div class="ctx-head-main">
        <span class="ctx-eyebrow">{{ t('ai.contextTitle') }}</span>
        <strong class="ctx-project">{{ ai.workspace.project?.name || t('ai.noProject') }}</strong>
      </div>
      <button type="button" class="ctx-close" :title="t('ai.closeContext')" @click="emit('close')">
        <Icon name="panel-left-close" :size="14" />
      </button>
    </header>

    <div class="ctx-search">
      <Icon name="search" :size="12" class="ctx-search-icon" />
      <input
        v-model="query"
        type="text"
        class="ctx-search-input"
        :placeholder="t('ai.contextSearchPlaceholder')"
        spellcheck="false"
        :aria-label="t('ai.contextSearchPlaceholder')"
      />
      <button v-if="query" type="button" class="ctx-search-clear" @click="query = ''">
        <Icon name="x" :size="11" />
      </button>
    </div>

    <!-- 分析入口 -->
    <div class="ctx-actions">
      <button
        class="ctx-action miyo-btn"
        :disabled="ai.analyzing || !hasProjectContext"
        @click="ai.loadDependencies()"
      >
        <Icon name="network" :size="13" />
        <span>{{ t('ai.dependencyBtn') }}</span>
        <span v-if="ai.dependencyReport" class="ctx-count">
          {{ ai.dependencyReport.edges.length }}
        </span>
      </button>
      <button
        class="ctx-action miyo-btn"
        :disabled="ai.analyzing || !hasProjectContext"
        @click="ai.loadCoverage()"
      >
        <Icon name="gauge" :size="13" />
        <span>{{ t('ai.coverageBtn') }}</span>
        <span v-if="ai.coverageReport" class="ctx-count">{{ ai.coverageReport.score }}</span>
      </button>
    </div>

    <div v-if="!hasProjectContext" class="ctx-guidance">
      <Icon name="folder" :size="18" />
      <p>{{ t('ai.contextNeedProject') }}</p>
    </div>

    <template v-else>
      <div v-if="query && !hasAnyMatch" class="ctx-guidance">
        <Icon name="search" :size="18" />
        <p>{{ t('ai.contextNoMatches') }}</p>
      </div>

      <!-- 接口 -->
      <section v-if="!query || filteredEndpoints.length" class="ctx-group">
        <button type="button" class="ctx-group-head" @click="endpointsOpen = !endpointsOpen">
          <Icon :name="endpointsOpen ? 'chevron-down' : 'chevron-right'" :size="11" />
          <span class="ctx-group-title">
            {{ t('ai.contextEndpoints', { n: filteredEndpoints.length }) }}
          </span>
          <span class="ctx-group-line"></span>
        </button>
        <div v-show="endpointsOpen" class="ctx-list">
          <div v-if="filteredEndpoints.length === 0" class="ctx-empty">
            {{ t('ai.contextNoEndpoints') }}
          </div>
          <button
            v-for="ep in visibleEndpoints"
            :key="ep.id"
            class="ctx-row"
            :title="t('ai.quick.cases')"
            @click="askCases(ep.id, ep.name)"
          >
            <span class="miyo-method method-badge" :class="methodBadgeTone(ep.method)">
              {{ ep.method }}
            </span>
            <span class="ctx-row-main">
              <span class="ctx-row-name">{{ ep.name }}</span>
              <span class="ctx-row-path">{{ ep.path }}</span>
            </span>
            <Icon name="arrow-up-right" :size="11" class="ctx-row-arrow" />
          </button>
          <button
            v-if="hiddenEndpoints > 0"
            type="button"
            class="ctx-more"
            @click="endpointLimit += ENDPOINT_PAGE"
          >
            {{ t('ai.showMore', { n: hiddenEndpoints }) }}
          </button>
        </div>
      </section>

      <!-- 业务流程（场景） -->
      <section v-if="!query || filteredScenarios.length" class="ctx-group">
        <button type="button" class="ctx-group-head" @click="scenariosOpen = !scenariosOpen">
          <Icon :name="scenariosOpen ? 'chevron-down' : 'chevron-right'" :size="11" />
          <span class="ctx-group-title">
            {{ t('ai.contextScenarios', { n: filteredScenarios.length }) }}
          </span>
          <span class="ctx-group-line"></span>
        </button>
        <div v-show="scenariosOpen" class="ctx-list">
          <div v-if="ai.scenarios.length === 0" class="ctx-guidance compact">
            <Icon name="beaker" :size="16" />
            <p>{{ t('ai.contextNoScenarios') }}</p>
          </div>
          <button
            v-for="sc in visibleScenarios"
            :key="sc.id"
            class="ctx-row"
            @click="runScenario(sc.id)"
          >
            <Icon name="beaker" :size="12" class="text-accent" />
            <span class="ctx-row-main">
              <span class="ctx-row-name">{{ sc.name }}</span>
            </span>
            <span class="ctx-count">{{ sc.steps.length }}</span>
          </button>
          <button
            v-if="hiddenScenarios > 0"
            type="button"
            class="ctx-more"
            @click="scenarioLimit += SCENARIO_PAGE"
          >
            {{ t('ai.showMore', { n: hiddenScenarios }) }}
          </button>
        </div>
      </section>
    </template>
  </aside>
</template>

<style scoped>
.ctx-panel {
  height: 100%;
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}
.ctx-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--sp-2);
}
.ctx-head-main {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.ctx-eyebrow {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.05em;
}
.ctx-project {
  font-size: var(--fs-sm);
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ctx-close {
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.ctx-close:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.ctx-search {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  height: 30px;
  padding: 0 var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-input);
  color: var(--text-3);
}
.ctx-search:focus-within {
  border-color: var(--accent);
}
.ctx-search-icon {
  flex: none;
}
.ctx-search-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: var(--text-1);
  font-size: var(--fs-xs);
}
.ctx-search-clear {
  flex: none;
  display: inline-flex;
  border: none;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
  padding: 1px;
}
.ctx-actions {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--sp-2);
}
/* 视觉（边框/底色/字号/高度/hover）由 miyo-btn 全局类单源提供；此处只留布局职责。 */
.ctx-action {
  gap: 5px;
  min-width: 0;
  padding-inline: var(--sp-2);
  font-size: var(--fs-xxs);
}
.ctx-count {
  margin-left: auto;
  padding: 0 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-1);
  font-size: var(--fs-2xxs);
  font-variant-numeric: tabular-nums;
}
.ctx-group {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  min-width: 0;
}
.ctx-group-head {
  display: flex;
  align-items: center;
  gap: 4px;
  width: 100%;
  padding: 2px 0;
  border: none;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.ctx-group-title {
  font-size: var(--fs-2xxs);
  font-weight: 600;
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.04em;
  white-space: nowrap;
}
.ctx-group-line {
  flex: 1;
  height: 1px;
  background: var(--border);
}
.ctx-list {
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.ctx-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: 5px var(--sp-2);
  border-radius: var(--radius-sm);
  border: none;
  background: none;
  color: var(--text-2);
  font-size: var(--fs-xs);
  cursor: pointer;
  text-align: left;
  min-width: 0;
}
.ctx-row:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.ctx-row-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.ctx-row-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ctx-row-path {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
}
.ctx-row-arrow {
  flex: none;
  color: var(--text-3);
  opacity: 0;
  transition: opacity var(--dur) var(--ease);
}
.ctx-row:hover .ctx-row-arrow {
  opacity: 1;
  color: var(--accent);
}
.method-badge {
  flex: none;
  font-size: var(--fs-2xxs);
}
.ctx-empty,
.ctx-guidance {
  padding: var(--sp-2);
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.ctx-guidance {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--sp-2);
  text-align: center;
  padding: var(--sp-4) var(--sp-2);
}
.ctx-guidance.compact {
  padding: var(--sp-2);
}
.ctx-guidance p {
  margin: 0;
  line-height: 1.6;
}
.ctx-more {
  margin-top: 2px;
  padding: 4px 8px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--accent);
  font-size: var(--fs-2xxs);
  cursor: pointer;
}
.ctx-more:hover {
  background: var(--bg-hover);
}
.text-accent {
  color: var(--accent);
}
</style>
