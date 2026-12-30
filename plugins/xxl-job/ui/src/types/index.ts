export interface SidecarHealth {
  status: string
  sidecar_version: string
  protocol_version: number
  api_version: number
  uptime_ms: number
  storage_ok: boolean
  storage_keys: number
  test_mode: boolean
  operations: string[]
  storage_error?: string | null
}

export interface SidecarErrorBody {
  code: string
  message: string
  retryable: boolean
  details?: unknown
}

export interface OperationEnvelope<T> {
  success: boolean
  data?: T
  error?: SidecarErrorBody
}

export interface SidecarRuntimeEvent {
  phase: 'starting' | 'running' | 'restarting' | 'stopped' | 'error'
  pid: number | null
  sidecarVersion: string
  restarts: number
  lastError: string
  updatedAt: number
}

export interface SidecarEventRecord {
  event: string
  payload: unknown
  receivedAt: number
}

export interface StorageGetData {
  key: string
  value: unknown
}

export interface StorageSetData {
  key: string
  saved: boolean
}

export interface StorageDeleteData {
  key: string
  deleted: boolean
}

export interface StorageKeysData {
  keys: string[]
}

export type AuthKind = 'legacy' | 'sso'
export type InstanceEnvironment = string

export interface HttpsConfig {
  verify_tls: boolean
  ca_cert?: string | null
}

export interface AdminInstanceView {
  instance_id: string
  name: string
  base_url: string
  username: string
  xxl_job_version: string
  timeout_ms: number
  https: HttpsConfig
  is_default: boolean
  is_production: boolean
  environment?: InstanceEnvironment | null
  has_password: boolean
  auth_type?: AuthKind
  authenticated: boolean
  session_expired: boolean
  state: string
  last_error?: string | null
  created_at_ms: number
  updated_at_ms: number
}

export interface AdminListData {
  instances: AdminInstanceView[]
  default_instance_id?: string | null
}

export interface AdminSaveParams {
  instance_id?: string
  name: string
  base_url: string
  username: string
  password?: string
  xxl_job_version?: string
  timeout_ms?: number
  https?: HttpsConfig
  is_default?: boolean
  is_production?: boolean
  environment?: InstanceEnvironment
}

export interface AdminTestParams {
  instance_id?: string
  base_url?: string
  username?: string
  password?: string
  xxl_job_version?: string
  timeout_ms?: number
  https?: HttpsConfig
}

export interface AdminTestData {
  reachable: boolean
  authenticated: boolean
  auth_type: AuthKind
  detect_order: string[]
}

export interface AdminDeleteData {
  instance_id: string
  deleted: boolean
  session_released: boolean
}

export interface AdminDuplicateData {
  instance: AdminInstanceView
}

export interface AdminSaveData {
  instance: AdminInstanceView
}

export interface AdminSetDefaultData {
  default_instance_id: string
}

export interface SessionLoginData {
  instance_id: string
  authenticated: boolean
  auth_type: AuthKind
}

export interface SessionStatusData {
  instance_id: string
  authenticated: boolean
  session_expired: boolean
  auth_type?: AuthKind
  state: string
  last_error?: string | null
}

export interface DashboardTrendPoint {
  date: string
  total: number | null
  success: number | null
  failure: number | null
}

export interface DashboardExecutorStatus {
  id: number
  appname: string
  title: string
  online: boolean
  online_nodes: number
  address_list: string
}

export interface DashboardFailureRank {
  job_id: number
  job_name?: string | null
  failure_count: number
}

export interface DashboardLogRecord {
  id: number
  job_group: number
  job_id: number
  job_name?: string | null
  trigger_time?: string | null
  trigger_code: number
  trigger_msg: string
  handle_time?: string | null
  handle_code: number
  handle_msg: string
  executor_address: string
  executor_handler: string
  success: boolean
  failed: boolean
  running: boolean
}

export interface DashboardOverview {
  generated_at_ms: number
  profile: string
  job_total: number
  job_running: number | null
  job_stopped: number | null
  executor_total: number
  executor_online: number | null
  executor_online_nodes: number | null
  logs_supported: boolean
  logs_unsupported_reason?: string | null
  today_trigger: number | null
  today_success: number | null
  today_failure: number | null
  trends: DashboardTrendPoint[]
  executors: DashboardExecutorStatus[]
  failure_ranking: DashboardFailureRank[]
  failure_sample_limit: number
  recent_records: DashboardLogRecord[]
  recent_failures: DashboardLogRecord[]
  recent_executions: DashboardLogRecord[]
  warnings: string[]
}

export interface PageResult<T> {
  items: T[]
  total: number
  offset: number
  limit: number
}

export interface JobRecord {
  id: number
  name?: string
  jobDesc?: string
  jobGroup?: number
  author?: string
  alarmEmail?: string
  scheduleType?: string
  scheduleConf?: string
  misfireStrategy?: string
  executorRouteStrategy?: string
  executorHandler?: string
  executorParam?: string
  executorBlockStrategy?: string
  executorTimeout?: number
  executorFailRetryCount?: number
  glueType?: string
  glueSource?: string
  glueRemark?: string
  glueUpdatetime?: unknown
  childJobId?: string
  triggerStatus?: number
  triggerLastTime?: number
  triggerNextTime?: number
  addTime?: unknown
  updateTime?: unknown
  [key: string]: unknown
}

export interface ExecutorRecord {
  id: number
  appname: string
  title: string
  name?: string
  addressType?: number
  addressList?: string
  accessToken?: string | null
  updateTime?: unknown
  registryList?: string[]
  [key: string]: unknown
}

export interface ExecutorDetail {
  id: number
  appname: string
  title?: string | null
  name?: string | null
  address_type: number
  address_list?: string | null
  update_time?: unknown
  access_token?: string | null
  registry_nodes: string[]
  configured_addresses: string[]
}

export interface ExecutorMeta {
  profile: string
  family: 'legacy' | 'v33' | 'v35' | string
  executor_title_field: 'title' | 'name' | string
  executor_appname_editable: boolean
  executor_access_token_supported: boolean
}


export interface LogRecord {
  id: number
  job_group: number
  job_id: number
  job_name?: string | null
  trigger_time?: string | null
  trigger_code: number
  trigger_msg: string
  handle_time?: string | null
  handle_code: number
  handle_msg: string
  executor_address: string
  executor_handler: string
  executor_param?: string
  executor_sharding_param?: string
  executor_fail_retry_count?: number
  alarm_status?: number
  [key: string]: unknown
}

export interface LogExecDetail {
  log_id: number
  from_line_num: number
  to_line_num: number
  log_content: string
  is_end: boolean
  truncated: boolean
  next_from_line_num: number
}

export interface LogMeta {
  profile: string
  family: 'legacy' | 'v33' | 'v35' | string
  logs_require_job_id: boolean
  log_kill_supported: boolean
  log_retry_supported: boolean
  log_segment_max_bytes: number
  log_trigger_filter_scan_limit: number
}

export interface DashboardSettings {
  autoRefreshSec: number
  locale: 'auto' | 'zh' | 'en'
}

export interface GlueCurrent {
  glue_type: string
  glue_source: string
  glue_remark: string
  glue_updatetime: unknown
}

export interface GlueVersion {
  id: number
  glue_type: string
  glue_source: string
  glue_remark: string
  add_time?: string | null
  update_time?: unknown
  operator?: string | null
}

export interface GlueHistoryResult {
  job_id: number
  current: GlueCurrent
  versions: GlueVersion[]
  history_limit: number
  operator_supported: boolean
  rollback_supported: boolean
}

export interface GlueSaveResult {
  job_id: number
  glue_type: string
  glue_source: string
  glue_remark: string
  glue_updatetime?: unknown
}

export interface GlueRollbackResult {
  job_id: number
  restored_from: number
  glue_type: string
  glue_source: string
  glue_remark: string
  save_result: unknown
}
