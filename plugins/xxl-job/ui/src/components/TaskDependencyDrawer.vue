<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import StatePanel from './StatePanel.vue'
import { t } from '../i18n'
import { jobApi } from '../services/api'
import { jobName } from '../services/display'
import {
  DEP_NODE_HEIGHT,
  DEP_NODE_WIDTH,
  buildDependencyGraph,
  dependencyComponent,
  dependencyNeighborhood,
  layoutDependencyGraph,
  relatedSubgraph,
  type DependencyEdge,
  type DependencyLayoutDirection,
  type DependencyNode,
  type DependencyPoint,
} from '../services/taskDependencies'
import type { ExecutorRecord, JobRecord } from '../types'

const props = defineProps<{
  open: boolean
  instanceId: string
  instanceName: string
  focusJob?: JobRecord | null
  executors?: ExecutorRecord[]
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'open-job', payload: { jobId: number; jobGroup: number | null; name: string }): void
}>()

const SCAN_PAGE_SIZE = 100
const MAX_SCAN_PAGES = 20

const loading = ref(false)
const error = ref('')
const jobs = ref<JobRecord[]>([])
const scannedTotal = ref(0)
const truncated = ref(false)
const layoutDirection = ref<DependencyLayoutDirection>('horizontal')
const scale = ref(1)
const pan = ref({ x: 0, y: 0 })
const positions = ref<Record<number, DependencyPoint>>({})
const activeNodeId = ref<number | null>(null)
const wrapEl = ref<HTMLElement | null>(null)

let controller: AbortController | null = null
let loadSeq = 0
let dragState: {
  id: number
  startX: number
  startY: number
  originX: number
  originY: number
  moved: boolean
} | null = null
let panState: {
  startX: number
  startY: number
  originX: number
  originY: number
} | null = null

const fullGraph = computed(() =>
  buildDependencyGraph(jobs.value, props.executors ?? [], props.focusJob),
)
const graph = computed(() =>
  props.focusJob
    ? dependencyComponent(fullGraph.value, props.focusJob.id)
    : relatedSubgraph(fullGraph.value),
)
const neighborhood = computed(() => {
  if (activeNodeId.value === null) {
    return { upstream: new Set<number>(), downstream: new Set<number>() }
  }
  return dependencyNeighborhood(graph.value, activeNodeId.value)
})
const selectedNode = computed(
  () => graph.value.nodes.find((node) => node.id === activeNodeId.value) ?? null,
)
const cycleNodeIds = computed(() => {
  const ids = new Set<number>()
  for (const cycle of graph.value.cycles) {
    for (const id of cycle) ids.add(id)
  }
  return ids
})
const cycleList = computed(() => graph.value.cycles.map((cycle) => cycleText(cycle)))
const missingPreview = computed(() => graph.value.missingReferences.slice(0, 8))
const isolatedCount = computed(
  () => fullGraph.value.nodes.filter((node) => node.parentIds.length === 0 && node.childIds.length === 0).length,
)
const focusName = computed(() => {
  if (!props.focusJob) return ''
  return jobName(props.focusJob) || `#${props.focusJob.id}`
})
const stageStyle = computed(() => ({
  transform: `translate(${pan.value.x}px, ${pan.value.y}px) scale(${scale.value})`,
}))
const stageSize = computed(() => {
  const points = Object.values(positions.value)
  if (points.length === 0) return { width: 1, height: 1 }
  return {
    width: Math.max(1, Math.max(...points.map((point) => point.x)) + DEP_NODE_WIDTH + 200),
    height: Math.max(1, Math.max(...points.map((point) => point.y)) + DEP_NODE_HEIGHT + 200),
  }
})

function errorMessage(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? ''}`
  }
  return err instanceof Error ? err.message : String(err)
}

function isCancelled(err: unknown): boolean {
  if (!err || typeof err !== 'object') return false
  const e = err as { code?: string; name?: string }
  return e.name === 'AbortError' || (typeof e.code === 'string' && e.code.includes('CANCELLED'))
}

async function load(): Promise<void> {
  const instanceId = props.instanceId
  if (!instanceId) {
    jobs.value = []
    error.value = ''
    return
  }
  loadSeq += 1
  const seq = loadSeq
  controller?.abort()
  const abort = new AbortController()
  controller = abort
  loading.value = true
  error.value = ''
  truncated.value = false
  scannedTotal.value = 0
  jobs.value = []
  try {
    const collected: JobRecord[] = []
    let offset = 0
    let total = 0
    for (let pageIndex = 0; pageIndex < MAX_SCAN_PAGES; pageIndex += 1) {
      const result = await jobApi.list(
        { instanceId, offset, pagesize: SCAN_PAGE_SIZE },
        abort.signal,
      )
      if (seq !== loadSeq) return
      total = result.total
      collected.push(...result.items)
      offset += result.items.length
      if (result.items.length < SCAN_PAGE_SIZE || offset >= result.total) break
    }
    jobs.value = collected
    scannedTotal.value = total
    truncated.value = total > offset
    activeNodeId.value = props.focusJob?.id ?? null
    await nextTick()
    applyLayout(true)
  } catch (err) {
    if (seq === loadSeq && !isCancelled(err)) error.value = errorMessage(err)
  } finally {
    if (seq === loadSeq) loading.value = false
  }
}

function applyLayout(fit: boolean): void {
  positions.value = layoutDependencyGraph(graph.value, layoutDirection.value)
  void nextTick(() => centerView(fit))
}

function centerOnNode(node: DependencyNode): void {
  activeNodeId.value = node.id
  const pos = positions.value[node.id]
  const wrap = wrapEl.value
  if (!pos || !wrap) return
  pan.value = {
    x: wrap.clientWidth / 2 - (pos.x + DEP_NODE_WIDTH / 2) * scale.value,
    y: wrap.clientHeight / 2 - (pos.y + DEP_NODE_HEIGHT / 2) * scale.value,
  }
}

function centerView(fit = false): void {
  const wrap = wrapEl.value
  const nodes = graph.value.nodes
  if (!wrap || nodes.length === 0) return
  const xs: number[] = []
  const ys: number[] = []
  for (const node of nodes) {
    const pos = positions.value[node.id]
    if (!pos) continue
    xs.push(pos.x)
    ys.push(pos.y)
  }
  if (xs.length === 0) return
  const minX = Math.min(...xs)
  const maxX = Math.max(...xs)
  const minY = Math.min(...ys)
  const maxY = Math.max(...ys)
  const contentW = maxX - minX + DEP_NODE_WIDTH
  const contentH = maxY - minY + DEP_NODE_HEIGHT
  const viewportW = wrap.clientWidth
  const viewportH = wrap.clientHeight
  if (fit) {
    const nextScale = Math.min(viewportW / contentW, viewportH / contentH, 1)
    scale.value = Math.max(0.45, Math.min(1, nextScale))
  }
  pan.value = {
    x: (viewportW - contentW * scale.value) / 2 - minX * scale.value,
    y: (viewportH - contentH * scale.value) / 2 - minY * scale.value,
  }
}

function zoomBy(factor: number): void {
  scale.value = Math.max(0.4, Math.min(1.8, Number((scale.value * factor).toFixed(3))))
}

function onWheel(event: WheelEvent): void {
  if (loading.value || graph.value.nodes.length === 0) return
  zoomBy(event.deltaY < 0 ? 1.1 : 0.9)
}

function onNodePointerDown(node: DependencyNode, event: PointerEvent): void {
  if (event.button !== 0) return
  const pos = positions.value[node.id]
  if (!pos) return
  event.stopPropagation()
  event.preventDefault()
  dragState = {
    id: node.id,
    startX: event.clientX,
    startY: event.clientY,
    originX: pos.x,
    originY: pos.y,
    moved: false,
  }
  window.addEventListener('pointermove', onPointerMove)
  window.addEventListener('pointerup', onPointerUp)
}

function onCanvasPointerDown(event: PointerEvent): void {
  if ((event.target as Element | null)?.closest('.dep-node')) return
  if (event.button !== 0) return
  panState = {
    startX: event.clientX,
    startY: event.clientY,
    originX: pan.value.x,
    originY: pan.value.y,
  }
  window.addEventListener('pointermove', onPointerMove)
  window.addEventListener('pointerup', onPointerUp)
}

function onPointerMove(event: PointerEvent): void {
  if (dragState) {
    const dx = (event.clientX - dragState.startX) / scale.value
    const dy = (event.clientY - dragState.startY) / scale.value
    if (Math.abs(dx) > 3 || Math.abs(dy) > 3) dragState.moved = true
    positions.value = {
      ...positions.value,
      [dragState.id]: {
        x: dragState.originX + dx,
        y: dragState.originY + dy,
      },
    }
    return
  }
  if (panState) {
    pan.value = {
      x: panState.originX + (event.clientX - panState.startX),
      y: panState.originY + (event.clientY - panState.startY),
    }
  }
}

function onPointerUp(): void {
  if (dragState && !dragState.moved) {
    activeNodeId.value = dragState.id
  }
  dragState = null
  panState = null
  window.removeEventListener('pointermove', onPointerMove)
  window.removeEventListener('pointerup', onPointerUp)
}

function nodeLabel(node: DependencyNode): string {
  return node.missing
    ? t('tasks.dependencies.missingNode', { id: node.id })
    : node.name || t('tasks.unnamed')
}

function nodeStatusLabel(node: DependencyNode): string {
  if (node.missing) return t('tasks.dependencies.missingStatus')
  return node.running ? t('tasks.running') : t('tasks.stopped')
}

function nodeStatusClass(node: DependencyNode): string {
  if (node.missing) return 'status status--failed'
  return node.running ? 'status status--success' : 'status status--muted'
}

function nodeClass(node: DependencyNode): Record<string, boolean> {
  const upstream = neighborhood.value.upstream.has(node.id)
  const downstream = neighborhood.value.downstream.has(node.id)
  const isActive = node.id === activeNodeId.value
  return {
    'dep-node--focus': isActive,
    'dep-node--upstream': !isActive && upstream,
    'dep-node--downstream': !isActive && downstream,
    'dep-node--related': !isActive && (upstream || downstream),
    'dep-node--missing': node.missing,
    'dep-node--cycle': cycleNodeIds.value.has(node.id),
    'dep-node--dimmed': activeNodeId.value !== null && !isActive && !upstream && !downstream,
  }
}

function nodeStyle(node: DependencyNode): Record<string, string> {
  const pos = positions.value[node.id] ?? { x: 0, y: 0 }
  return {
    left: `${pos.x}px`,
    top: `${pos.y}px`,
    width: `${DEP_NODE_WIDTH}px`,
    minHeight: `${DEP_NODE_HEIGHT}px`,
  }
}

function edgePath(edge: DependencyEdge): string {
  const from = positions.value[edge.from]
  const to = positions.value[edge.to]
  if (!from || !to) return ''
  if (layoutDirection.value === 'horizontal') {
    if (to.x < from.x) {
      const x1 = from.x + DEP_NODE_WIDTH / 2
      const y1 = from.y + DEP_NODE_HEIGHT
      const x2 = to.x + DEP_NODE_WIDTH / 2
      const y2 = to.y + DEP_NODE_HEIGHT
      const curve = Math.max(42, Math.abs(y1 - y2) * 0.3)
      return `M ${x1} ${y1} C ${x1} ${y1 + curve}, ${x2} ${y2 + curve}, ${x2} ${y2}`
    }
    const x1 = from.x + DEP_NODE_WIDTH
    const y1 = from.y + DEP_NODE_HEIGHT / 2
    const x2 = to.x
    const y2 = to.y + DEP_NODE_HEIGHT / 2
    const curve = Math.max(40, Math.abs(x2 - x1) * 0.5)
    return `M ${x1} ${y1} C ${x1 + curve} ${y1}, ${x2 - curve} ${y2}, ${x2} ${y2}`
  }
  if (to.y < from.y) {
    const x1 = from.x + DEP_NODE_WIDTH
    const y1 = from.y + DEP_NODE_HEIGHT / 2
    const x2 = to.x + DEP_NODE_WIDTH
    const y2 = to.y + DEP_NODE_HEIGHT / 2
    const curve = Math.max(42, Math.abs(x1 - x2) * 0.3)
    return `M ${x1} ${y1} C ${x1 + curve} ${y1}, ${x2 + curve} ${y2}, ${x2} ${y2}`
  }
  const x1 = from.x + DEP_NODE_WIDTH / 2
  const y1 = from.y + DEP_NODE_HEIGHT
  const x2 = to.x + DEP_NODE_WIDTH / 2
  const y2 = to.y
  const curve = Math.max(40, Math.abs(y2 - y1) * 0.5)
  return `M ${x1} ${y1} C ${x1} ${y1 + curve}, ${x2} ${y2 - curve}, ${x2} ${y2}`
}

function edgeActive(edge: DependencyEdge): boolean {
  if (activeNodeId.value === null) return false
  const focus = activeNodeId.value
  const up = neighborhood.value.upstream
  const down = neighborhood.value.downstream
  const upstreamEdge =
    (edge.from === focus || up.has(edge.from)) && (edge.to === focus || up.has(edge.to))
  const downstreamEdge =
    (edge.from === focus || down.has(edge.from)) && (edge.to === focus || down.has(edge.to))
  return upstreamEdge || downstreamEdge
}

function cycleText(cycle: number[]): string {
  if (cycle.length === 0) return ''
  return [...cycle, cycle[0]].map((id) => `#${id}`).join(' → ')
}

function idList(ids: number[]): string {
  return ids.length === 0 ? '—' : ids.map((id) => `#${id}`).join(', ')
}

function jumpToNode(node: DependencyNode): void {
  if (node.missing) return
  emit('open-job', {
    jobId: node.id,
    jobGroup: node.jobGroup,
    name: node.name,
  })
}

function close(): void {
  emit('close')
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && props.open) close()
}

watch(
  () => props.open,
  (open) => {
    if (open) {
      void load()
    } else {
      loadSeq += 1
      controller?.abort()
      controller = null
      loading.value = false
      error.value = ''
      jobs.value = []
      activeNodeId.value = null
    }
  },
  { immediate: true },
)

watch(
  () => props.instanceId,
  () => {
    if (props.open) void load()
  },
)

watch(
  [
    () => graph.value.nodes.map((node) => node.id).join('|'),
    () => graph.value.edges.map((edge) => edge.key).join('|'),
    layoutDirection,
  ],
  () => {
    if (!props.open || loading.value) return
    applyLayout(true)
  },
)

onMounted(() => {
  window.addEventListener('keydown', onKeydown)
})

onBeforeUnmount(() => {
  loadSeq += 1
  controller?.abort()
  controller = null
  dragState = null
  panState = null
  window.removeEventListener('pointermove', onPointerMove)
  window.removeEventListener('pointerup', onPointerUp)
  window.removeEventListener('keydown', onKeydown)
})
</script>

<template>
  <div v-if="open" class="dependency-overlay" @click.self="close">
    <section
      class="dependency-panel"
      role="dialog"
      aria-modal="true"
      :aria-label="t('tasks.dependencies.title')"
    >
      <header class="dependency-head">
        <div class="dependency-head__title">
          <div class="dependency-head__title-row">
            <h2>{{ t('tasks.dependencies.title') }}</h2>
            <span class="badge">{{ instanceName }}</span>
          </div>
          <p class="muted">
            {{ focusName
              ? t('tasks.dependencies.focusSubtitle', { name: focusName })
              : t('tasks.dependencies.globalSubtitle') }}
          </p>
        </div>
        <button class="btn btn--small" type="button" @click="close">
          <AppIcon name="x" :size="14" />
          {{ t('common.close') }}
        </button>
      </header>

      <div class="dependency-toolbar">
        <div class="dependency-segment" role="group" :aria-label="t('tasks.dependencies.layout')">
          <button
            type="button"
            class="dependency-segment__button"
            :class="{ 'dependency-segment__button--active': layoutDirection === 'horizontal' }"
            @click="layoutDirection = 'horizontal'"
          >
            {{ t('tasks.dependencies.horizontal') }}
          </button>
          <button
            type="button"
            class="dependency-segment__button"
            :class="{ 'dependency-segment__button--active': layoutDirection === 'vertical' }"
            @click="layoutDirection = 'vertical'"
          >
            {{ t('tasks.dependencies.vertical') }}
          </button>
        </div>
        <div class="dependency-toolbar__stats">
          <span class="dependency-stat">{{ t('tasks.dependencies.nodes', { count: graph.nodes.length }) }}</span>
          <span class="dependency-stat">{{ t('tasks.dependencies.edges', { count: graph.edges.length }) }}</span>
          <span v-if="graph.missingReferences.length" class="dependency-stat dependency-stat--warn">
            {{ t('tasks.dependencies.missing', { count: graph.missingReferences.length }) }}
          </span>
          <span v-if="graph.cycles.length" class="dependency-stat dependency-stat--bad">
            {{ t('tasks.dependencies.cycles', { count: graph.cycles.length }) }}
          </span>
        </div>
        <div class="dependency-toolbar__zoom">
          <button
            class="btn btn--small"
            type="button"
            :aria-label="t('tasks.dependencies.zoomOut')"
            :title="t('tasks.dependencies.zoomOut')"
            :disabled="!graph.nodes.length"
            @click="zoomBy(0.9)"
          >
            −
          </button>
          <span class="mono dependency-zoom-value">{{ Math.round(scale * 100) }}%</span>
          <button
            class="btn btn--small"
            type="button"
            :aria-label="t('tasks.dependencies.zoomIn')"
            :title="t('tasks.dependencies.zoomIn')"
            :disabled="!graph.nodes.length"
            @click="zoomBy(1.1)"
          >
            +
          </button>
          <button
            class="btn btn--small"
            type="button"
            :disabled="!graph.nodes.length"
            @click="centerView(true)"
          >
            {{ t('tasks.dependencies.center') }}
          </button>
        </div>
      </div>

      <div class="dependency-body">
        <StatePanel v-if="loading" kind="loading" :message="t('tasks.dependencies.loading')" />
        <StatePanel
          v-else-if="error"
          kind="error"
          :title="t('tasks.dependencies.loadFailed')"
          :message="error"
        >
          <button class="btn btn--small" type="button" @click="load">
            {{ t('common.retry') }}
          </button>
        </StatePanel>
        <StatePanel
          v-else-if="graph.nodes.length === 0"
          kind="empty"
          :title="t('tasks.dependencies.emptyTitle')"
          :message="t('tasks.dependencies.emptyMessage')"
        />

        <template v-else>
          <div
            v-if="graph.cycles.length || graph.missingReferences.length || truncated"
            class="dependency-alerts"
          >
            <p v-if="truncated" class="notice notice--warn">
              {{ t('tasks.dependencies.scanTruncated', { count: scannedTotal }) }}
            </p>
            <p v-if="graph.cycles.length" class="notice notice--warn">
              <strong>{{ t('tasks.dependencies.cycleDetected') }}</strong>
              {{ cycleList.join('；') }}
            </p>
            <p v-if="graph.missingReferences.length" class="notice notice--warn">
              <strong>{{ t('tasks.dependencies.missingDetected') }}</strong>
              <span v-for="reference in missingPreview" :key="`${reference.parentId}-${reference.missingId}`">
                #{{ reference.parentId }} → #{{ reference.missingId }}
              </span>
              <span v-if="graph.missingReferences.length > missingPreview.length">
                {{ t('tasks.dependencies.moreIssues', { count: graph.missingReferences.length - missingPreview.length }) }}
              </span>
            </p>
          </div>

          <div class="dependency-workspace">
            <div ref="wrapEl" class="dependency-canvas-wrap">
              <div
                class="dependency-canvas"
                @pointerdown="onCanvasPointerDown"
                @wheel.prevent="onWheel"
              >
                <div class="dependency-stage" :style="stageStyle">
                  <svg class="dependency-edges" :width="stageSize.width" :height="stageSize.height" aria-hidden="true">
                    <defs>
                      <marker id="dep-arrow" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                        <path d="M 0 0 L 10 5 L 0 10 z" class="dependency-arrow" />
                      </marker>
                      <marker id="dep-arrow-active" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                        <path d="M 0 0 L 10 5 L 0 10 z" class="dependency-arrow dependency-arrow--active" />
                      </marker>
                      <marker id="dep-arrow-cycle" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
                        <path d="M 0 0 L 10 5 L 0 10 z" class="dependency-arrow dependency-arrow--cycle" />
                      </marker>
                    </defs>
                    <path
                      v-for="edge in graph.edges"
                      :key="edge.key"
                      :d="edgePath(edge)"
                      class="dependency-edge"
                      :class="{
                        'dependency-edge--active': edgeActive(edge),
                        'dependency-edge--cycle': edge.cycle,
                      }"
                      :marker-end="edge.cycle
                        ? 'url(#dep-arrow-cycle)'
                        : edgeActive(edge)
                          ? 'url(#dep-arrow-active)'
                          : 'url(#dep-arrow)'"
                    />
                  </svg>
                  <div
                    v-for="node in graph.nodes"
                    :key="node.id"
                    class="dep-node"
                    :class="nodeClass(node)"
                    :style="nodeStyle(node)"
                    role="button"
                    tabindex="0"
                    @pointerdown="onNodePointerDown(node, $event)"
                    @keydown.enter.prevent="activeNodeId = node.id"
                    @keydown.space.prevent="activeNodeId = node.id"
                  >
                    <div class="dep-node__top">
                      <span class="dep-node__name">{{ nodeLabel(node) }}</span>
                      <span class="dep-node__id mono">#{{ node.id }}</span>
                    </div>
                    <div class="dep-node__meta">
                      <span class="dep-node__executor">{{ node.missing ? '—' : node.executorName }}</span>
                      <span class="dep-node__handler mono">{{ node.missing ? '—' : node.executorHandler || '—' }}</span>
                    </div>
                    <div class="dep-node__foot">
                      <span :class="nodeStatusClass(node)">{{ nodeStatusLabel(node) }}</span>
                      <span v-if="node.childIds.length" class="dep-node__count">
                        {{ t('tasks.dependencies.childrenCount', { count: node.childIds.length }) }}
                      </span>
                    </div>
                  </div>
                </div>
              </div>
              <div class="dependency-legend">
                <span class="dependency-legend__item"><i class="dependency-legend__dot dependency-legend__dot--focus" />{{ t('tasks.dependencies.legendFocus') }}</span>
                <span class="dependency-legend__item"><i class="dependency-legend__dot dependency-legend__dot--upstream" />{{ t('tasks.dependencies.legendUpstream') }}</span>
                <span class="dependency-legend__item"><i class="dependency-legend__dot dependency-legend__dot--downstream" />{{ t('tasks.dependencies.legendDownstream') }}</span>
                <span class="dependency-legend__item"><i class="dependency-legend__dot dependency-legend__dot--missing" />{{ t('tasks.dependencies.legendMissing') }}</span>
              </div>
            </div>

            <aside class="dependency-side">
              <template v-if="selectedNode">
                <div class="dependency-side__head">
                  <div>
                    <h3>{{ nodeLabel(selectedNode) }}</h3>
                    <span class="muted mono">#{{ selectedNode.id }}</span>
                  </div>
                  <span :class="nodeStatusClass(selectedNode)">{{ nodeStatusLabel(selectedNode) }}</span>
                </div>
                <p v-if="selectedNode.missing" class="notice notice--warn">
                  {{ t('tasks.dependencies.missingDetail', { id: selectedNode.id }) }}
                </p>
                <dl class="dependency-detail-grid">
                  <div>
                    <dt>{{ t('tasks.dependencies.executor') }}</dt>
                    <dd>{{ selectedNode.missing ? '—' : selectedNode.executorName || '—' }}</dd>
                  </div>
                  <div>
                    <dt>{{ t('tasks.dependencies.handler') }}</dt>
                    <dd class="mono">{{ selectedNode.missing ? '—' : selectedNode.executorHandler || '—' }}</dd>
                  </div>
                  <div>
                    <dt>{{ t('tasks.dependencies.parents') }}</dt>
                    <dd class="mono">{{ idList(selectedNode.parentIds) }}</dd>
                  </div>
                  <div>
                    <dt>{{ t('tasks.dependencies.children') }}</dt>
                    <dd class="mono">{{ idList(selectedNode.childIds) }}</dd>
                  </div>
                </dl>
                <div class="dependency-side__actions">
                  <button class="btn btn--small" type="button" @click="centerOnNode(selectedNode)">
                    {{ t('tasks.dependencies.centerNode') }}
                  </button>
                  <button
                    class="btn btn--small btn--primary"
                    type="button"
                    :disabled="selectedNode.missing"
                    @click="jumpToNode(selectedNode)"
                  >
                    {{ t('tasks.dependencies.jump') }}
                  </button>
                </div>
              </template>
              <template v-else>
                <div class="dependency-side__head">
                  <div>
                    <h3>{{ t('tasks.dependencies.overview') }}</h3>
                    <span class="muted">{{ instanceName }}</span>
                  </div>
                </div>
                <p class="muted">
                  {{ focusName
                    ? t('tasks.dependencies.focusHint')
                    : t('tasks.dependencies.globalHint', { isolated: isolatedCount }) }}
                </p>
              </template>

              <div class="dependency-side__issues">
                <h4>{{ t('tasks.dependencies.issues') }}</h4>
                <p v-if="!graph.cycles.length && !graph.missingReferences.length" class="muted dependency-issue-empty">
                  {{ t('tasks.dependencies.noIssues') }}
                </p>
                <div v-if="graph.cycles.length" class="dependency-issue-group">
                  <span class="status status--failed">{{ t('tasks.dependencies.cycleDetected') }}</span>
                  <span v-for="(cycle, index) in cycleList" :key="index" class="mono dependency-issue-text">
                    {{ cycle }}
                  </span>
                </div>
                <div v-if="graph.missingReferences.length" class="dependency-issue-group">
                  <span class="status status--failed">{{ t('tasks.dependencies.missingDetected') }}</span>
                  <span
                    v-for="reference in graph.missingReferences"
                    :key="`${reference.parentId}-${reference.missingId}`"
                    class="mono dependency-issue-text"
                  >
                    #{{ reference.parentId }} {{ reference.parentName }} → #{{ reference.missingId }}
                  </span>
                </div>
              </div>
            </aside>
          </div>
        </template>
      </div>
    </section>
  </div>
</template>
