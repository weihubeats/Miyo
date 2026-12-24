/**
 * 集群健康 / Consumer Group 列表与 Lag 概览共享 Store。
 *
 * 加载策略（按需加载，避免启动期拉取大量资源与 host TIMEOUT）：
 * 1. 启动期只加载 `clusterHealth` 聚合快照，不拉取 Topic / Group 列表；
 * 2. `groupList` / `groupOverview` 仅在进入 Consumer Groups 工作区时加载；
 * 3. `groupOverview` 按 `group_ids` 每批 100 个 Group 渐进汇总，单批失败/超时只影响该批，
 *    其余批次继续并保留已加载数据；
 * 4. 10s 短期缓存 + 同连接 in-flight 去重；切换连接/重连通过 seq 丢弃过期响应；
 * 5. 失败批次可仅重试失败 Group（或失败的整批）。
 */
import { ref, shallowRef } from 'vue'
import { connectionErrorCode, connectionErrorMessage } from './connections'
import { getClusterHealth, type ClusterHealth } from './topics'
import {
  clearGroupOverviewCache,
  emptyGroupSummary,
  getConsumerGroupOverview,
  listConsumerGroups,
  type ConsumerGroupLagSummary,
  type ConsumerGroupListResult,
  type ConsumerGroupOverviewResult,
} from './groups'
import { chunkGroupIds, mergeOverviewGroups } from './groupLoading'

export const clusterHealth = shallowRef<ClusterHealth | null>(null)
export const clusterHealthLoading = ref(false)
export const clusterHealthError = ref('')

export const groupList = shallowRef<ConsumerGroupListResult | null>(null)
export const groupListLoading = ref(false)
export const groupListError = ref('')
export const groupListErrorCode = ref('')

export const groupOverview = shallowRef<ConsumerGroupOverviewResult | null>(null)
export const groupOverviewLoading = ref(false)
export const groupOverviewError = ref('')
export const groupOverviewErrorCode = ref('')
export const groupOverviewProgress = shallowRef({
  loaded: 0,
  total: 0,
  failed: 0,
  partial: false,
  active: false,
})

const GROUP_LIST_CACHE_TTL_MS = 10_000
const GROUP_OVERVIEW_CACHE_TTL_MS = 10_000

let listConnection = ''
let listAt = 0
let listSeq = 0
let listInFlight: Promise<void> | null = null

let healthConnection = ''
let healthSeq = 0
let healthInFlight: Promise<void> | null = null

let overviewConnection = ''
let overviewAt = 0
let overviewSeq = 0
let overviewInFlight: Promise<void> | null = null
let overviewAbort: AbortController | null = null

let syncKey = ''

function resetHealth(): void {
  healthSeq += 1
  healthConnection = ''
  healthInFlight = null
  clusterHealth.value = null
  clusterHealthError.value = ''
  clusterHealthLoading.value = false
}

function resetGroupList(): void {
  listSeq += 1
  listConnection = ''
  listAt = 0
  listInFlight = null
  groupList.value = null
  groupListError.value = ''
  groupListErrorCode.value = ''
  groupListLoading.value = false
}

function resetOverview(): void {
  overviewSeq += 1
  overviewConnection = ''
  overviewAt = 0
  overviewInFlight = null
  overviewAbort?.abort()
  overviewAbort = null
  groupOverview.value = null
  groupOverviewError.value = ''
  groupOverviewErrorCode.value = ''
  groupOverviewLoading.value = false
  groupOverviewProgress.value = {
    loaded: 0,
    total: 0,
    failed: 0,
    partial: false,
    active: false,
  }
}

export function resetClusterSnapshot(): void {
  syncKey = ''
  resetHealth()
  resetGroupList()
  resetOverview()
  clearGroupOverviewCache()
}

/** 加载集群健康快照；同连接并发调用复用同一个 Promise，force 只绕过已缓存结果。 */
export function loadClusterHealth(
  connectionId: string,
  options: { force?: boolean } = {},
): Promise<void> {
  if (!connectionId) {
    resetHealth()
    return Promise.resolve()
  }
  if (healthConnection !== connectionId) {
    resetHealth()
    healthConnection = connectionId
  }
  if (!options.force && clusterHealth.value) return Promise.resolve()
  if (healthInFlight) return healthInFlight

  const seq = ++healthSeq
  clusterHealthLoading.value = true
  clusterHealthError.value = ''
  const request = (async () => {
    try {
      const data = await getClusterHealth(connectionId)
      if (seq !== healthSeq) return
      clusterHealth.value = data
    } catch (err) {
      if (seq !== healthSeq) return
      clusterHealth.value = null
      clusterHealthError.value = connectionErrorMessage(err)
    } finally {
      if (seq === healthSeq) {
        clusterHealthLoading.value = false
        healthInFlight = null
      }
    }
  })()
  healthInFlight = request
  return request
}

/**
 * 轻量 Consumer Group 列表：单次 ListConsumerGroups，不读取成员与 Offset。
 * 失败时保留已有列表（刷新场景），由 UI 展示错误与重试入口。
 */
export function loadGroupList(
  connectionId: string,
  options: { force?: boolean } = {},
): Promise<void> {
  if (!connectionId) {
    resetGroupList()
    return Promise.resolve()
  }
  if (listConnection !== connectionId) {
    resetGroupList()
    listConnection = connectionId
  }
  if (
    !options.force &&
    groupList.value &&
    Date.now() - listAt < GROUP_LIST_CACHE_TTL_MS
  ) {
    return Promise.resolve()
  }
  if (listInFlight) return listInFlight

  const seq = ++listSeq
  groupListLoading.value = true
  groupListError.value = ''
  groupListErrorCode.value = ''
  const request = (async () => {
    try {
      const data = await listConsumerGroups(connectionId, { force: options.force })
      if (seq !== listSeq) return
      groupList.value = data
      listAt = Date.now()
    } catch (err) {
      if (seq !== listSeq) return
      // 刷新失败不丢弃此前成功加载的列表；首次失败时列表保持空并给出错误。
      groupListError.value = connectionErrorMessage(err)
      groupListErrorCode.value = connectionErrorCode(err)
    } finally {
      if (seq === listSeq) {
        groupListLoading.value = false
        listInFlight = null
      }
    }
  })()
  listInFlight = request
  return request
}

export interface LoadGroupOverviewOptions {
  force?: boolean
  /** 只刷新指定 Group（重试失败批次 / 失败 Group）。 */
  groupIds?: string[]
  /** 与现有概览合并（增量重试），不丢弃其他已成功 Group。 */
  merge?: boolean
}



/**
 * 渐进加载 Consumer Group Lag 概览：按 100 个 Group 一批调用后端，逐批更新结果。
 * 单批失败/超时只写入该批 Group 的 error，不阻断后续批次，也不清空已成功数据。
 */
export function loadGroupOverview(
  connectionId: string,
  options: LoadGroupOverviewOptions = {},
): Promise<void> {
  if (!connectionId) {
    resetOverview()
    return Promise.resolve()
  }
  if (overviewConnection !== connectionId) {
    resetOverview()
    overviewConnection = connectionId
  }
  const targeted = Boolean(options.groupIds?.length)
  if (
    !targeted &&
    !options.force &&
    groupOverview.value &&
    Date.now() - overviewAt < GROUP_OVERVIEW_CACHE_TTL_MS
  ) {
    return Promise.resolve()
  }
  if (overviewInFlight) return overviewInFlight

  const seq = ++overviewSeq
  const merge = Boolean(options.merge && overviewConnection === connectionId)
  const abortController = new AbortController()
  overviewAbort?.abort()
  overviewAbort = abortController
  groupOverviewLoading.value = true
  groupOverviewError.value = ''
  groupOverviewErrorCode.value = ''
  const request = (async () => {
    let firstError = ''
    try {
      // 需要先有轻量列表才能确定分批目标；失败时保留列表并记录错误。
      if (!groupList.value || listConnection !== connectionId) {
        await loadGroupList(connectionId)
      }
      if (seq !== overviewSeq) return
      if (listConnection !== connectionId) return
      if (!groupList.value && groupListError.value) {
        groupOverviewError.value = groupListError.value
        groupOverviewErrorCode.value = groupListErrorCode.value
        return
      }
      const availableIds = groupList.value?.groups.map((group) => group.group_id) ?? []
      const summaryById = new Map(
        (groupList.value?.groups ?? []).map((group) => [group.group_id, group]),
      )
      const targetIds = (options.groupIds?.length ? options.groupIds : availableIds).filter(
        (id) => availableIds.length === 0 || summaryById.has(id),
      )
      if (!targetIds.length) {
        groupOverview.value = {
          groups: merge ? (groupOverview.value?.groups ?? []) : [],
          simulated: false,
          queried_at_ms: Date.now(),
          total_group_count: availableIds.length,
          partial: false,
          failed_group_count: 0,
        }
        overviewAt = Date.now()
        return
      }

      const batches = chunkGroupIds(targetIds)
      let loaded = 0
      let failed = 0
      groupOverviewProgress.value = {
        loaded: 0,
        total: targetIds.length,
        failed: 0,
        partial: false,
        active: true,
      }
      for (const batch of batches) {
        if (seq !== overviewSeq) return
        let batchGroups: ConsumerGroupLagSummary[] = []
        try {
          const response = await getConsumerGroupOverview(connectionId, {
            groupIds: batch,
            signal: abortController.signal,
          })
          if (seq !== overviewSeq) return
          const returned = new Map(
            response.groups.map((group) => [group.group_id, group] as const),
          )
          batchGroups = batch.map((groupId) => {
            const found = returned.get(groupId)
            if (found) return found
            const base = summaryById.get(groupId)
            return base
              ? emptyGroupSummary(base, 'Broker 未返回该 Consumer Group 的概览数据')
              : emptyGroupSummary(
                  {
                    group_id: groupId,
                    state: 'Unknown',
                    simple_consumer_group: false,
                    group_type: 'Unknown',
                    simulated: false,
                  },
                  'Broker 未返回该 Consumer Group 的概览数据',
                )
          })
        } catch (err) {
          if (seq !== overviewSeq) return
          const message = connectionErrorMessage(err)
          if (!firstError) firstError = message
          batchGroups = batch.map((groupId) => {
            const base = summaryById.get(groupId)
            return base
              ? emptyGroupSummary(base, message)
              : emptyGroupSummary(
                  {
                    group_id: groupId,
                    state: 'Unknown',
                    simple_consumer_group: false,
                    group_type: 'Unknown',
                    simulated: false,
                  },
                  message,
                )
          })
        }
        loaded += batch.length
        const merged = mergeOverviewGroups(groupOverview.value, batchGroups, {
          merge: merge || loaded > batch.length,
          totalGroupCount: availableIds.length,
        })
        groupOverview.value = merged
        failed = merged.failed_group_count ?? 0
        groupOverviewProgress.value = {
          loaded,
          total: targetIds.length,
          failed,
          partial: failed > 0,
          active: true,
        }
      }
      if (seq !== overviewSeq) return
      overviewAt = Date.now()
      if (firstError) groupOverviewError.value = firstError
    } catch (err) {
      if (seq !== overviewSeq) return
      groupOverviewError.value = connectionErrorMessage(err)
      groupOverviewErrorCode.value = connectionErrorCode(err)
    } finally {
      if (seq === overviewSeq) {
        groupOverviewLoading.value = false
        const progress = groupOverviewProgress.value
        groupOverviewProgress.value = {
          ...progress,
          active: false,
        }
        overviewInFlight = null
        if (overviewAbort === abortController) overviewAbort = null
      }
    }
  })()
  overviewInFlight = request
  return request
}

/** 仅重试当前概览中失败（带 error）的 Group；没有失败项时退回完整刷新。 */
export function retryFailedGroupOverview(connectionId: string): Promise<void> {
  if (!connectionId) return Promise.resolve()
  const failedIds = (groupOverview.value?.groups ?? [])
    .filter((group) => Boolean(group.error))
    .map((group) => group.group_id)
  if (!failedIds.length) {
    return loadGroupOverview(connectionId, { force: true })
  }
  return loadGroupOverview(connectionId, {
    groupIds: failedIds,
    merge: true,
    force: true,
  })
}

/**
 * 由连接状态驱动同步：同连接同连接时间重复调用为 no-op（App 与 Overview 都可调用）。
 * 启动期只加载一次轻量健康快照（Broker / Partition / ISR 聚合）；
 * Topic 列表、Group 列表与 Lag 概览完全由进入对应工作区时按需加载。
 */
export function syncClusterSnapshot(
  connectionId: string,
  connected: boolean,
  connectedAtMs?: number | null,
): void {
  if (!connectionId || !connected) {
    if (syncKey !== '' || clusterHealth.value || groupList.value || groupOverview.value) {
      resetClusterSnapshot()
    }
    return
  }
  const key = `${connectionId}:${connectedAtMs ?? 0}`
  if (syncKey === key) return
  resetClusterSnapshot()
  syncKey = key
  void loadClusterHealth(connectionId, { force: true })
}

/** 手动刷新（概览 / Brokers）：只刷新健康快照与轻量 Group 列表；不触发全量 Group 概览/详情查询。 */
export function refreshClusterSnapshot(connectionId: string): void {
  if (!connectionId) return
  void loadClusterHealth(connectionId, { force: true })
  if (groupList.value || groupOverview.value) {
    void loadGroupList(connectionId, { force: true })
  }
}
