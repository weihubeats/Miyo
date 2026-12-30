import type { ExecutorRecord, JobRecord } from '../types'

export const DEP_NODE_WIDTH = 220
export const DEP_NODE_HEIGHT = 104
export const DEP_GAP_X = 76
export const DEP_GAP_Y = 22

export interface DependencyNode {
  id: number
  name: string
  jobGroup: number | null
  executorName: string
  executorHandler: string
  running: boolean
  missing: boolean
  childIds: number[]
  parentIds: number[]
}

export interface DependencyEdge {
  key: string
  from: number
  to: number
  cycle: boolean
  breakCycle: boolean
}

export interface MissingReference {
  parentId: number
  parentName: string
  missingId: number
}

export interface DependencyGraph {
  nodes: DependencyNode[]
  edges: DependencyEdge[]
  missingReferences: MissingReference[]
  cycles: number[][]
}

export interface DependencyNeighborhood {
  upstream: Set<number>
  downstream: Set<number>
}

export interface DependencyPoint {
  x: number
  y: number
}

export type DependencyLayoutDirection = 'horizontal' | 'vertical'

function jobTitle(job: JobRecord): string {
  return job.name || job.jobDesc || ''
}

export function parseChildJobIds(value: unknown): number[] {
  let raw = ''
  if (typeof value === 'string') raw = value
  else if (typeof value === 'number' && Number.isFinite(value)) raw = String(value)
  else if (Array.isArray(value)) {
    raw = value
      .map((item) => (typeof item === 'number' || typeof item === 'string' ? String(item) : ''))
      .join(',')
  }
  if (!raw.trim()) return []
  const seen = new Set<number>()
  const ids: number[] = []
  for (const token of raw.split(/[\s,;]+/)) {
    if (!/^\d+$/.test(token)) continue
    const id = Number(token)
    if (!Number.isSafeInteger(id) || id <= 0 || seen.has(id)) continue
    seen.add(id)
    ids.push(id)
  }
  return ids
}

function edgeKey(from: number, to: number): string {
  return `${from}->${to}`
}

function detectCycles(
  nodes: DependencyNode[],
  rawEdges: { from: number; to: number }[],
): { cycles: number[][]; cycleEdges: Set<string>; breakEdges: Set<string> } {
  const adjacency = new Map<number, number[]>()
  for (const node of nodes) adjacency.set(node.id, [])
  for (const edge of rawEdges) {
    const list = adjacency.get(edge.from)
    if (list) list.push(edge.to)
  }
  const state = new Map<number, 0 | 1 | 2>()
  for (const node of nodes) state.set(node.id, 0)
  const stack: number[] = []
  const cycles: number[][] = []
  const seen = new Set<string>()
  const cycleEdges = new Set<string>()
  const breakEdges = new Set<string>()

  function dfs(nodeId: number): void {
    state.set(nodeId, 1)
    stack.push(nodeId)
    for (const next of adjacency.get(nodeId) ?? []) {
      const nextState = state.get(next) ?? 0
      if (nextState === 1) {
        const startIndex = stack.indexOf(next)
        if (startIndex >= 0) {
          const slice = stack.slice(startIndex)
          const min = Math.min(...slice)
          const minIndex = slice.indexOf(min)
          const canonical = [...slice.slice(minIndex), ...slice.slice(0, minIndex)]
          const key = canonical.join('>')
          if (!seen.has(key)) {
            seen.add(key)
            cycles.push(canonical)
          }
          for (let i = startIndex; i < stack.length - 1; i += 1) {
            cycleEdges.add(edgeKey(stack[i], stack[i + 1]))
          }
          cycleEdges.add(edgeKey(stack[stack.length - 1], next))
          breakEdges.add(edgeKey(stack[stack.length - 1], next))
        }
      } else if (nextState === 0) {
        dfs(next)
      }
    }
    stack.pop()
    state.set(nodeId, 2)
  }

  for (const node of nodes) {
    if ((state.get(node.id) ?? 0) === 0) dfs(node.id)
  }
  return { cycles, cycleEdges, breakEdges }
}

export function buildDependencyGraph(
  inputJobs: JobRecord[],
  executors: ExecutorRecord[],
  focusJob?: JobRecord | null,
): DependencyGraph {
  const jobs = new Map<number, JobRecord>()
  for (const job of inputJobs) {
    if (Number.isFinite(job.id) && !jobs.has(job.id)) jobs.set(job.id, job)
  }
  if (focusJob && Number.isFinite(focusJob.id) && !jobs.has(focusJob.id)) {
    jobs.set(focusJob.id, focusJob)
  }
  const executorNames = new Map<number, string>()
  for (const executor of executors) {
    executorNames.set(executor.id, executor.title || executor.appname || `#${executor.id}`)
  }

  const nodes = new Map<number, DependencyNode>()
  for (const job of jobs.values()) {
    const group = Number(job.jobGroup)
    nodes.set(job.id, {
      id: job.id,
      name: jobTitle(job),
      jobGroup: Number.isFinite(group) && group > 0 ? group : null,
      executorName: Number.isFinite(group) && group > 0 ? (executorNames.get(group) ?? `#${group}`) : '—',
      executorHandler: job.executorHandler || '',
      running: job.triggerStatus === 1,
      missing: false,
      childIds: [],
      parentIds: [],
    })
  }

  const edgeMap = new Map<string, { from: number; to: number }>()
  const missingMap = new Map<number, DependencyNode>()
  const missingReferences: MissingReference[] = []

  for (const job of jobs.values()) {
    const parentName = jobTitle(job)
    for (const childId of parseChildJobIds(job.childJobId)) {
      if (!nodes.has(childId) && !missingMap.has(childId)) {
        missingMap.set(childId, {
          id: childId,
          name: '',
          jobGroup: null,
          executorName: '',
          executorHandler: '',
          running: false,
          missing: true,
          childIds: [],
          parentIds: [],
        })
      }
      const key = edgeKey(job.id, childId)
      if (!edgeMap.has(key)) edgeMap.set(key, { from: job.id, to: childId })
      if (!nodes.has(childId)) {
        missingReferences.push({
          parentId: job.id,
          parentName,
          missingId: childId,
        })
      }
    }
  }

  for (const [id, node] of missingMap) {
    if (!nodes.has(id)) nodes.set(id, node)
  }

  const rawEdges = Array.from(edgeMap.values())
  const { cycles, cycleEdges, breakEdges } = detectCycles(Array.from(nodes.values()), rawEdges)
  const edges: DependencyEdge[] = rawEdges.map((edge) => {
    const key = edgeKey(edge.from, edge.to)
    const fromNode = nodes.get(edge.from)
    const toNode = nodes.get(edge.to)
    if (fromNode && !fromNode.childIds.includes(edge.to)) fromNode.childIds.push(edge.to)
    if (toNode && !toNode.parentIds.includes(edge.from)) toNode.parentIds.push(edge.from)
    return {
      key,
      ...edge,
      cycle: cycleEdges.has(key),
      breakCycle: breakEdges.has(key),
    }
  })
  for (const node of nodes.values()) {
    node.childIds.sort((a, b) => a - b)
    node.parentIds.sort((a, b) => a - b)
  }

  missingReferences.sort((a, b) =>
    a.parentId === b.parentId ? a.missingId - b.missingId : a.parentId - b.parentId,
  )
  return {
    nodes: Array.from(nodes.values()),
    edges,
    missingReferences,
    cycles,
  }
}

export function dependencyNeighborhood(
  graph: DependencyGraph,
  nodeId: number,
): DependencyNeighborhood {
  const children = new Map<number, number[]>()
  const parents = new Map<number, number[]>()
  for (const node of graph.nodes) {
    children.set(node.id, [])
    parents.set(node.id, [])
  }
  for (const edge of graph.edges) {
    children.get(edge.from)?.push(edge.to)
    parents.get(edge.to)?.push(edge.from)
  }
  const walk = (map: Map<number, number[]>): Set<number> => {
    const found = new Set<number>()
    const stack = [...(map.get(nodeId) ?? [])]
    while (stack.length > 0) {
      const current = stack.pop()!
      if (current === nodeId || found.has(current)) continue
      found.add(current)
      for (const next of map.get(current) ?? []) stack.push(next)
    }
    return found
  }
  return {
    upstream: walk(parents),
    downstream: walk(children),
  }
}

function subgraphFromIds(graph: DependencyGraph, ids: Set<number>): DependencyGraph {
  const nodes = graph.nodes.filter((node) => ids.has(node.id))
  const edges = graph.edges.filter((edge) => ids.has(edge.from) && ids.has(edge.to))
  return {
    nodes,
    edges,
    missingReferences: graph.missingReferences.filter(
      (reference) => ids.has(reference.parentId) && ids.has(reference.missingId),
    ),
    cycles: graph.cycles.filter((cycle) => cycle.every((id) => ids.has(id))),
  }
}

export function dependencyComponent(graph: DependencyGraph, focusId: number): DependencyGraph {
  const ids = new Set<number>()
  const nodeIds = new Set(graph.nodes.map((node) => node.id))
  if (!nodeIds.has(focusId)) return { nodes: [], edges: [], missingReferences: [], cycles: [] }
  const stack = [focusId]
  while (stack.length > 0) {
    const current = stack.pop()!
    if (ids.has(current)) continue
    ids.add(current)
    for (const edge of graph.edges) {
      if (edge.from === current && !ids.has(edge.to)) stack.push(edge.to)
      if (edge.to === current && !ids.has(edge.from)) stack.push(edge.from)
    }
  }
  return subgraphFromIds(graph, ids)
}

export function relatedSubgraph(graph: DependencyGraph): DependencyGraph {
  const ids = new Set<number>()
  for (const node of graph.nodes) {
    if (node.parentIds.length > 0 || node.childIds.length > 0) ids.add(node.id)
  }
  return subgraphFromIds(graph, ids)
}

export function layoutDependencyGraph(
  graph: DependencyGraph,
  direction: DependencyLayoutDirection = 'horizontal',
): Record<number, DependencyPoint> {
  const nodes = graph.nodes
  if (nodes.length === 0) return {}
  const ids = nodes.map((node) => node.id)
  const idSet = new Set(ids)
  const forwardEdges = graph.edges.filter((edge) => !edge.breakCycle && idSet.has(edge.to))
  const indegree = new Map<number, number>()
  const outgoing = new Map<number, number[]>()
  for (const id of ids) {
    indegree.set(id, 0)
    outgoing.set(id, [])
  }
  for (const edge of forwardEdges) {
    outgoing.get(edge.from)?.push(edge.to)
    indegree.set(edge.to, (indegree.get(edge.to) ?? 0) + 1)
  }
  const levels = new Map<number, number>()
  for (const id of ids) levels.set(id, 0)
  const queue = ids
    .filter((id) => (indegree.get(id) ?? 0) === 0)
    .sort((a, b) => a - b)
  while (queue.length > 0) {
    const current = queue.shift()!
    for (const next of outgoing.get(current) ?? []) {
      levels.set(next, Math.max(levels.get(next) ?? 0, (levels.get(current) ?? 0) + 1))
      const remaining = (indegree.get(next) ?? 0) - 1
      indegree.set(next, remaining)
      if (remaining === 0) {
        queue.push(next)
        queue.sort((a, b) => a - b)
      }
    }
  }

  const layers = new Map<number, number[]>()
  for (const id of ids) {
    const level = levels.get(id) ?? 0
    const list = layers.get(level) ?? []
    list.push(id)
    layers.set(level, list)
  }

  const orderIndex = new Map<number, number>()
  const parentOrder = new Map<number, number[]>()
  for (const edge of forwardEdges) {
    const list = parentOrder.get(edge.to) ?? []
    list.push(edge.from)
    parentOrder.set(edge.to, list)
  }

  const sortedLevelKeys = Array.from(layers.keys()).sort((a, b) => a - b)
  for (const level of sortedLevelKeys) {
    const layer = layers.get(level) ?? []
    layer.sort((a, b) => {
      const orderA = averageOrder(parentOrder.get(a), orderIndex)
      const orderB = averageOrder(parentOrder.get(b), orderIndex)
      if (orderA !== orderB) return orderA - orderB
      return a - b
    })
    layer.forEach((id, index) => orderIndex.set(id, index))
  }

  const positions: Record<number, DependencyPoint> = {}
  for (const level of sortedLevelKeys) {
    const layer = layers.get(level) ?? []
    layer.forEach((id, index) => {
      if (direction === 'horizontal') {
        positions[id] = {
          x: level * (DEP_NODE_WIDTH + DEP_GAP_X),
          y: index * (DEP_NODE_HEIGHT + DEP_GAP_Y),
        }
      } else {
        positions[id] = {
          x: index * (DEP_NODE_WIDTH + DEP_GAP_X),
          y: level * (DEP_NODE_HEIGHT + DEP_GAP_Y),
        }
      }
    })
  }
  return positions
}

function averageOrder(parents: number[] | undefined, orderIndex: Map<number, number>): number {
  if (!parents || parents.length === 0) return Number.MAX_SAFE_INTEGER
  const orders = parents
    .map((parent) => orderIndex.get(parent))
    .filter((value): value is number => value !== undefined)
  if (orders.length === 0) return Number.MAX_SAFE_INTEGER
  return orders.reduce((sum, value) => sum + value, 0) / orders.length
}
