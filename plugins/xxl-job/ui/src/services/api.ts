import { sidecarRequest } from './sidecar'
import type {
  DashboardOverview,
  ExecutorDetail,
  ExecutorMeta,
  ExecutorRecord,
  GlueHistoryResult,
  GlueRollbackResult,
  JobRecord,
  LogExecDetail,
  LogMeta,
  LogRecord,
  PageResult,
} from '../types'

const signalOptions = (signal?: AbortSignal) => (signal ? { signal } : {})

export const dashboardApi = {
  overview: (instanceId: string, days = 7, signal?: AbortSignal) =>
    sidecarRequest<DashboardOverview>(
      'dashboard.overview',
      { instance_id: instanceId, days },
      signalOptions(signal),
    ),
}

export interface JobListParams {
  instanceId: string
  jobGroup?: number
  triggerStatus?: number
  keyword?: string
  executorHandler?: string
  author?: string
  offset?: number
  pagesize?: number
}

export const jobApi = {
  list: (params: JobListParams, signal?: AbortSignal) =>
    sidecarRequest<PageResult<JobRecord>>(
      'job.list',
      {
        instance_id: params.instanceId,
        job_group: params.jobGroup ?? -1,
        trigger_status: params.triggerStatus ?? -1,
        keyword: params.keyword ?? '',
        executor_handler: params.executorHandler ?? '',
        author: params.author ?? '',
        offset: params.offset ?? 0,
        pagesize: params.pagesize ?? 20,
      },
      signalOptions(signal),
    ),
  get: (instanceId: string, id: number, signal?: AbortSignal) =>
    sidecarRequest<JobRecord>(
      'job.get',
      { instance_id: instanceId, id },
      signalOptions(signal),
    ),
  create: (instanceId: string, job: Record<string, unknown>) =>
    sidecarRequest<unknown>('job.insert', { instance_id: instanceId, job }),
  update: (instanceId: string, job: Record<string, unknown>) =>
    sidecarRequest<unknown>('job.update', { instance_id: instanceId, job }),
  remove: (instanceId: string, id: number) =>
    sidecarRequest<unknown>('job.delete', { instance_id: instanceId, id }),
  start: (instanceId: string, id: number) =>
    sidecarRequest<unknown>('job.start', { instance_id: instanceId, id }),
  stop: (instanceId: string, id: number) =>
    sidecarRequest<unknown>('job.stop', { instance_id: instanceId, id }),
  trigger: (instanceId: string, id: number, executorParam: string, addressList: string) =>
    sidecarRequest<unknown>('job.trigger', {
      instance_id: instanceId,
      id,
      executor_param: executorParam,
      address_list: addressList,
    }),
  nextTriggerTime: (instanceId: string, scheduleType: string, scheduleConf: string, signal?: AbortSignal) =>
    sidecarRequest<{ times: string[] }>(
      'job.next_trigger_time',
      { instance_id: instanceId, schedule_type: scheduleType, schedule_conf: scheduleConf },
      signalOptions(signal),
    ),
}

export interface ExecutorListParams {
  instanceId: string
  appname?: string
  title?: string
  offset?: number
  pagesize?: number
}

export const executorApi = {
  list: (params: ExecutorListParams, signal?: AbortSignal) =>
    sidecarRequest<PageResult<ExecutorRecord>>(
      'executor.list',
      {
        instance_id: params.instanceId,
        appname: params.appname ?? '',
        title: params.title ?? '',
        offset: params.offset ?? 0,
        pagesize: params.pagesize ?? 20,
      },
      signalOptions(signal),
    ),
  meta: (instanceId: string, signal?: AbortSignal) =>
    sidecarRequest<ExecutorMeta>(
      'executor.meta',
      { instance_id: instanceId },
      signalOptions(signal),
    ),
  load: (instanceId: string, id: number, signal?: AbortSignal) =>
    sidecarRequest<ExecutorRecord>(
      'executor.load',
      { instance_id: instanceId, id },
      signalOptions(signal),
    ),
  registry: (instanceId: string, id: number, signal?: AbortSignal) =>
    sidecarRequest<ExecutorDetail>(
      'executor.registry',
      { instance_id: instanceId, id },
      signalOptions(signal),
    ),
  create: (instanceId: string, executor: Record<string, unknown>, signal?: AbortSignal) =>
    sidecarRequest<unknown>(
      'executor.insert',
      { instance_id: instanceId, executor },
      signalOptions(signal),
    ),
  update: (instanceId: string, executor: Record<string, unknown>, signal?: AbortSignal) =>
    sidecarRequest<unknown>(
      'executor.update',
      { instance_id: instanceId, executor },
      signalOptions(signal),
    ),
  remove: (instanceId: string, id: number) =>
    sidecarRequest<unknown>('executor.delete', { instance_id: instanceId, id }),
}

export const glueApi = {
  get: (instanceId: string, id: number, signal?: AbortSignal) =>
    sidecarRequest<{
      job_id: number
      glue_type: string
      glue_source: string
      glue_remark: string
      glue_updatetime?: unknown
      job: JobRecord
    }>('glue.get', { instance_id: instanceId, job_id: id }, signalOptions(signal)),
  save: (instanceId: string, id: number, glueSource: string, glueRemark: string) =>
    sidecarRequest<unknown>('glue.save', {
      instance_id: instanceId,
      id,
      glue_source: glueSource,
      glue_remark: glueRemark,
    }),
  history: (instanceId: string, jobId: number, signal?: AbortSignal) =>
    sidecarRequest<GlueHistoryResult>(
      'glue.history',
      { instance_id: instanceId, job_id: jobId },
      signalOptions(signal),
    ),
  rollback: (instanceId: string, jobId: number, logId: number) =>
    sidecarRequest<GlueRollbackResult>('glue.rollback', {
      instance_id: instanceId,
      job_id: jobId,
      log_id: logId,
    }),
}

export interface LogListParams {
  instanceId: string
  jobGroup?: number
  jobId?: number
  logStatus?: number
  triggerResult?: number
  filterTime?: string
  offset?: number
  pagesize?: number
}

export const logApi = {
  meta: (instanceId: string, signal?: AbortSignal) =>
    sidecarRequest<LogMeta>(
      'log.meta',
      { instance_id: instanceId },
      signalOptions(signal),
    ),
  list: (params: LogListParams, signal?: AbortSignal) =>
    sidecarRequest<PageResult<LogRecord>>(
      'log.list',
      {
        instance_id: params.instanceId,
        job_group: params.jobGroup ?? -1,
        job_id: params.jobId ?? 0,
        log_status: params.logStatus ?? -1,
        trigger_result: params.triggerResult ?? 0,
        filter_time: params.filterTime ?? '',
        offset: params.offset ?? 0,
        pagesize: params.pagesize ?? 50,
      },
      signalOptions(signal),
    ),
  get: (instanceId: string, jobGroup: number, jobId: number, logId: number, signal?: AbortSignal) =>
    sidecarRequest<LogRecord>(
      'log.get',
      { instance_id: instanceId, job_group: jobGroup, job_id: jobId, log_id: logId },
      signalOptions(signal),
    ),
  execDetail: (instanceId: string, logId: number, fromLineNum: number, signal?: AbortSignal) =>
    sidecarRequest<LogExecDetail>(
      'log.exec_detail',
      { instance_id: instanceId, log_id: logId, from_line_num: fromLineNum },
      signalOptions(signal),
    ),
  kill: (instanceId: string, id: number) =>
    sidecarRequest<unknown>('log.kill', { instance_id: instanceId, id }),
}
