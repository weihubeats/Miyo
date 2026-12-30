import { describe, expect, it } from 'vitest'
import {
  detailStatusView,
  hasAccessToken,
  listRegistryNodes,
  matchesExecutorFilters,
  recordStatusView,
} from './executorDisplay'
import type { ExecutorDetail, ExecutorRecord } from '../types'

function record(overrides: Partial<ExecutorRecord>): ExecutorRecord {
  return {
    id: 1,
    appname: 'app-executor',
    title: '执行器',
    addressType: 0,
    addressList: '',
    registryList: [],
    ...overrides,
  }
}

const autoOnline = record({
  id: 1,
  title: '自动在线',
  addressType: 0,
  registryList: ['http://10.0.0.1:9999', 'http://10.0.0.2:9999'],
})
const autoOffline = record({ id: 2, title: '自动离线', addressType: 0, registryList: [] })
const manualConfigured = record({
  id: 3,
  title: '手动已配置',
  addressType: 1,
  addressList: 'http://10.0.0.3:9999,http://10.0.0.4:9999',
  registryList: ['http://10.0.0.3:9999', 'http://10.0.0.4:9999'],
})
const manualUnconfigured = record({
  id: 4,
  title: '手动未配置',
  addressType: 1,
  addressList: '',
  registryList: [],
})

describe('executor display', () => {
  it('never treats manual addresses as registered nodes', () => {
    expect(listRegistryNodes(manualConfigured)).toEqual([])
    expect(recordStatusView(manualConfigured).key).toBe('executors.statusManual')
    expect(recordStatusView(manualUnconfigured).key).toBe('executors.statusUnconfigured')
    expect(recordStatusView(autoOnline).key).toBe('executors.statusOnline')
    expect(recordStatusView(autoOffline).key).toBe('executors.statusOffline')
  })

  it('filters by registration mode and online status', () => {
    const cases = [
      { filter: 'online', ids: [1] },
      { filter: 'offline', ids: [2] },
      { filter: 'manualConfigured', ids: [3] },
      { filter: 'manualUnconfigured', ids: [4] },
    ] as const
    const all = [autoOnline, autoOffline, manualConfigured, manualUnconfigured]
    for (const item of cases) {
      expect(
        all
          .filter((row) => matchesExecutorFilters(row, 'all', item.filter))
          .map((row) => row.id),
      ).toEqual(item.ids)
    }
    expect(
      all
        .filter((row) => matchesExecutorFilters(row, 'auto', 'all'))
        .map((row) => row.id),
    ).toEqual([1, 2])
    expect(
      all
        .filter((row) => matchesExecutorFilters(row, 'manual', 'manualConfigured'))
        .map((row) => row.id),
    ).toEqual([3])
  })

  it('derives detail status and access token presence without exposing values', () => {
    const detail: ExecutorDetail = {
      id: 9,
      appname: 'detail-executor',
      title: '详情执行器',
      address_type: 0,
      address_list: '',
      access_token: 'secret-token',
      registry_nodes: ['http://10.0.0.9:9999'],
      configured_addresses: [],
    }
    expect(detailStatusView(detail).key).toBe('executors.statusOnline')
    expect(hasAccessToken(detail)).toBe(true)
    expect(hasAccessToken({ ...detail, access_token: '   ' })).toBe(false)
    expect(hasAccessToken({ ...detail, access_token: null })).toBe(false)
    expect(
      detailStatusView({
        ...detail,
        address_type: 1,
        access_token: null,
        registry_nodes: [],
        configured_addresses: ['http://10.0.0.10:9999'],
      }).key,
    ).toBe('executors.statusManual')
  })
})
