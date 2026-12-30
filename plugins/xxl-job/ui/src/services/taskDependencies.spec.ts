import { describe, expect, it } from 'vitest'
import {
  DEP_NODE_HEIGHT,
  DEP_NODE_WIDTH,
  buildDependencyGraph,
  dependencyComponent,
  dependencyNeighborhood,
  layoutDependencyGraph,
  parseChildJobIds,
  relatedSubgraph,
} from './taskDependencies'
import type { ExecutorRecord, JobRecord } from '../types'

function job(id: number, name: string, childJobId = '', triggerStatus = 0): JobRecord {
  return {
    id,
    name,
    jobDesc: name,
    jobGroup: 1,
    executorHandler: `handler${id}`,
    triggerStatus,
    childJobId,
  }
}

const executors: ExecutorRecord[] = [
  { id: 1, appname: 'order-executor', title: '订单执行器' },
]

describe('task dependency graph', () => {
  it('parses only real numeric childJobId references', () => {
    expect(parseChildJobIds(' 2, 3,2; 44 ')).toEqual([2, 3, 44])
    expect(parseChildJobIds('')).toEqual([])
    expect(parseChildJobIds(null)).toEqual([])
    expect(parseChildJobIds('abc, 0, -1, 3')).toEqual([3])
  })

  it('builds parent-child edges without guessing from names', () => {
    const jobs = [
      job(1, '父任务', '2,3', 1),
      job(2, '子任务 A'),
      job(3, '子任务 B'),
      job(4, '父任务 子任务 A'),
    ]
    const graph = buildDependencyGraph(jobs, executors)
    expect(graph.edges.map((edge) => edge.key)).toEqual(['1->2', '1->3'])
    expect(graph.nodes.find((node) => node.id === 4)?.parentIds).toEqual([])
    expect(graph.nodes.find((node) => node.id === 1)?.childIds).toEqual([2, 3])
    expect(graph.nodes.find((node) => node.id === 1)?.executorName).toBe('订单执行器')
    expect(graph.nodes.find((node) => node.id === 1)?.running).toBe(true)
  })

  it('creates missing nodes and dangling reference diagnostics', () => {
    const graph = buildDependencyGraph([job(1, '父任务', '2,99'), job(2, '子任务')], executors)
    const missing = graph.nodes.find((node) => node.id === 99)
    expect(missing?.missing).toBe(true)
    expect(graph.missingReferences).toEqual([
      { parentId: 1, parentName: '父任务', missingId: 99 },
    ])
    expect(graph.edges.find((edge) => edge.to === 99)?.key).toBe('1->99')
  })

  it('detects cycles including self references', () => {
    const graph = buildDependencyGraph(
      [job(1, 'A', '2'), job(2, 'B', '3'), job(3, 'C', '1')],
      executors,
    )
    expect(graph.cycles).toHaveLength(1)
    expect(graph.cycles[0]).toEqual([1, 2, 3])
    expect(graph.edges.filter((edge) => edge.cycle)).toHaveLength(3)

    const self = buildDependencyGraph([job(7, 'Self', '7')], executors)
    expect(self.cycles).toEqual([[7]])
    expect(self.edges[0].cycle).toBe(true)
  })

  it('computes upstream, downstream, component and related subgraphs', () => {
    const graph = buildDependencyGraph(
      [job(1, 'A', '2'), job(2, 'B', '3'), job(3, 'C'), job(10, 'isolated')],
      executors,
    )
    const neighborhood = dependencyNeighborhood(graph, 2)
    expect(Array.from(neighborhood.upstream)).toEqual([1])
    expect(Array.from(neighborhood.downstream)).toEqual([3])
    expect(dependencyComponent(graph, 2).nodes.map((node) => node.id).sort((a, b) => a - b)).toEqual([
      1, 2, 3,
    ])
    expect(relatedSubgraph(graph).nodes.map((node) => node.id).sort((a, b) => a - b)).toEqual([
      1, 2, 3,
    ])
  })

  it('lays out graphs without node overlap in both directions', () => {
    const graph = buildDependencyGraph(
      [
        job(1, 'A', '2,3'),
        job(2, 'B', '4,5'),
        job(3, 'C', '5,6'),
        job(4, 'D'),
        job(5, 'E'),
        job(6, 'F'),
        job(7, 'G', '2'),
      ],
      executors,
    )
    for (const direction of ['horizontal', 'vertical'] as const) {
      const positions = layoutDependencyGraph(graph, direction)
      const ids = graph.nodes.map((node) => node.id)
      for (let i = 0; i < ids.length; i += 1) {
        for (let j = i + 1; j < ids.length; j += 1) {
          const a = positions[ids[i]]
          const b = positions[ids[j]]
          const overlaps =
            Math.abs(a.x - b.x) < DEP_NODE_WIDTH && Math.abs(a.y - b.y) < DEP_NODE_HEIGHT
          expect(overlaps, `${direction} overlap between ${ids[i]} and ${ids[j]}`).toBe(false)
        }
      }
    }
  })
})
