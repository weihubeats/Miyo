/**
 * useMiyoApi：Tauri IPC 的统一前端封装（Vue 3 Composable）。
 *
 * 职责：
 * 1. 把 `invoke('plugin:miyo|command', args)` 收敛为类型安全的 API 方法（类型来自 miyoApi.d.ts）；
 *    前缀 `plugin:miyo` 对应 miyo-tauri 插件名（`Builder::new("miyo")`），
 *    插件命令必须带命名空间，与 capabilities 里 `miyo:default` 权限对应；
 * 2. 统一错误处理：后端 `{ code, message }` → 携带 code 的 Error；
 * 3. 维护「当前激活项目 / 环境」的响应式缓存，与后端 RwLock 状态保持单向同步；
 * 4. `pending` 标志位供全局 loading 指示。
 *
 * 用法：
 * ```ts
 * const api = useMiyoApi()
 * const projects = await api.getProjects()
 * api.saveProject({ ... })          // 失败时抛出携带 code 的 Error
 * api.setActiveProject(projects[0].id)  // 自动同步 activeProject 响应式缓存
 * ```
 */
import { invoke } from '@tauri-apps/api/core'
import { join as tauriPathJoin } from '@tauri-apps/api/path'
import { ref } from 'vue'
import { useProgress } from '@/composables/useProgress'
import { tFallback } from '@/stores/locale'
import { errorText } from '@/utils/errorText'
import type {
  AiSessionView,
  AiSettingsView,
  AiMessageView,
  AiMessagePage,
  AuthSpec,
  AgentIntegrationStatus,
  AgentStatusInfo,
  JavaClassListResponse,
  JavaClassStats,
  JavaAgentConstructorInfo,
  JavaAgentInvokeResponse,
  JavaAgentMethodInfo,
  JavaAgentParamAdapterInfo,
  JavaTypeSchema,
  JavaAttachSessionSnapshot,
  JavaBeanInfo,
  JavaClassInfo,
  JavaDebugProject,
  JavaDiscoveredRuntime,
  JavaFolder,
  JavaFolderOrderPatch,
  JavaInvocationRecord,
  JavaInvokeResponse,
  JavaMethodInfo,
  JavaMethodOrderPatch,
  JavaProcessInfo,
  JavaProcessListSummary,
  JavaRuntimeInfo,
  JavaSpringStatus,
  RunSavedJavaMethodArgs,
  SavedJavaMethod,
  BackupSummary,
  BodySpec,
  CodeLang,
  CommandError,
  CurlParsed,
  Endpoint,
  EndpointSummary,
  CollectionResult,
  CookieEntry,
  EndpointResult,
  Environment,
  EnvExchangeFormat,
  EnvironmentVariable,
  ExecuteRequestArgs,
  ExportedEnv,
  FixProposal,
  CoverageReport,
  DependencyReport,
  ScenarioDraftResult,
  ScenarioDraftView,
  TestCaseDraft,
  ImportedEnv,
  ExecuteResponse,
  ExportFormat,
  ExportedDoc,
  Folder,
  GlobalParam,
  GrpcInvokeArgs,
  GrpcInvokeResult,
  HttpMethod,
  ImportResult,
  KeyValue,
  LoadResult,
  LoadSchedule,
  LogFile,
  MockRule,
  MockRequestLog,
  OAuth2Token,
  Project,
  ProjectStat,
  ProjectQualityStat,
  RecentActivity,
  McpPermissionStatus,
  McpToolStatus,
  ProxyTestResult,
  TlsSettings,
  RequestExample,
  RequestHistory,
  RequestSpec,
  ProtoFile,
  ResponseExample,
  Scenario,
  ScenarioLibraryItem,
  ScenarioFolder,
  ScenarioFolderDeleteMode,
  ScenarioFolderDeleteOutcome,
  StepCondition,
  StepLoop,
  ScenarioRunResult,
  ScenarioRunSummary,
  ScenarioRunDetail,
  TestSuiteWithItems,
  TestSuite,
  TestSuiteItem,
  TestRunBatch,
  TestBatchDetail,
  RunTestBatchArgs,
  RunHistoryPage,
  RunHistoryArgs,
  RunHistoryTrendBucket,
  BackupExportDoc,
  SeqCounter,
  ServiceCatalog,
  RemoteProjectEntry,
  SyncPullPreview,
  SyncPullResult,
  SyncPushResult,
  SyncRemote,
  SyncRemoteConfig,
  Team,
  TestCase,
  ScenarioAssertionRule,
  ScenarioExtractRule,
  StepRetry,
  MatrixRunOutcome,
  TestCaseRun,
  TestCaseRunSummary,
  TestCaseStatus,
} from '@/types/miyoApi'

/** 插件命令统一前缀：`plugin:{插件名}|{命令名}`。 */
const PLUGIN = 'plugin:miyo'

/** 后端 `{ code, message }` → 前端 Error（code 挂载在 err.code，供程序化分支）。 */
export function toFoxError(raw: unknown): Error {
  if (raw && typeof raw === 'object' && 'message' in raw) {
    const { code, message } = raw as CommandError
    const err = new Error(typeof message === 'string' ? message : errorText(message))
    Object.defineProperty(err, 'code', { value: code, enumerable: true })
    return err
  }
  // 非 {code,message} 形态（裸字符串 / 插件桥接层异常 / undefined）：
  // 一律经 errorText 归一，绝不产出 "[object Object]"。
  return raw instanceof Error ? raw : new Error(errorText(raw))
}

/** 提示去重：同一会话只提示一次，避免批量环境列表解密失败时重复弹出。 */
let decryptionWarned = false

function warnDecryptionFailed(): void {
  if (decryptionWarned) return
  decryptionWarned = true
  import('@/composables/useToast').then(({ useToast }) => {
    useToast().error(tFallback('miyoapi.decryptFailTitle'), {
      message: tFallback('miyoapi.decryptWarning'),
      duration: 0,
    })
  })
}

/**
 * quiet 的 in-flight 去重表：同命令 + 同参数的并发请求复用同一 Promise。
 *
 * 场景：切 Tab 时多个组件同时挂载各自发 `list_*`，同键请求只打一次 IPC。
 * 仅合并「在途」请求，不缓存已完成结果——零陈旧风险（需要结果缓存另行设计）。
 */
const quietInflight = new Map<string, Promise<unknown>>()

/**
 * 静默 invoke（无全局进度条）：高频纯读路径用——切 Tab 的示例/用例加载、
 * 历史刷新、Mock 轮询等走 `run()` 会让顶部进度条在 `Promise.all` 下抖动。
 * 写操作继续走 `run()`。
 */
async function quiet<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const key = `${command} ${JSON.stringify(args ?? {})}`
  const hit = quietInflight.get(key)
  if (hit) return hit as Promise<T>
  const p = (async () => {
    try {
      return await invoke<T>(`${PLUGIN}|${command}`, args)
    } catch (e) {
      const err = toFoxError(e)
      if ('code' in err && err.code === 'DECRYPT') {
        warnDecryptionFailed()
      }
      throw err
    }
  })()
  quietInflight.set(key, p)
  void p.catch(() => {}).finally(() => quietInflight.delete(key))
  return p
}

/** 路径拼接：@tauri-apps/api/path join 的统一出口（导出/保存文件流用，
 *  6 处组件直调 path API 的散点收进 api 层）。 */
const joinPath = tauriPathJoin

/** 统一的带错误映射的 invoke 封装（自动加插件命名空间前缀）。 */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(`${PLUGIN}|${command}`, args)
  } catch (e) {
    const err = toFoxError(e)
    if ('code' in err && err.code === 'DECRYPT') {
      warnDecryptionFailed()
    }
    throw err
  }
}

/**
 * 模块级单例状态。
 *
 * pending / inflight / activeProject / activeEnvironment 必须全局唯一：
 * 全仓 25+ 处 `useMiyoApi()` 若各自持有一套计数器，任一实例的并发归零都会
 * 提前收尾全局进度条，activeProject 缓存也会分叉（历史缺陷，勿回退为函数内状态）。
 */
const pending = ref(false)

const progress = useProgress()

/** 激活项目 / 环境的响应式缓存（由 setActive* 命令同步）。 */
const activeProject = ref<Project | null>(null)
const activeEnvironment = ref<Environment | null>(null)

/** 并发请求深度：归零时才结束进度条，避免嵌套请求提前收尾。 */
let inflight = 0

/** 执行一个异步任务并维护 pending 状态与顶部进度条。 */
async function run<T>(task: () => Promise<T>): Promise<T> {
  if (inflight === 0) {
    pending.value = true
    progress.start()
  }
  inflight += 1
  try {
    return await task()
  } finally {
    inflight -= 1
    if (inflight === 0) {
      pending.value = false
      progress.done()
    }
  }
}

export function useMiyoApi() {
  // ---------- 项目 ----------
  const getProjects = () => run(() => call<Project[]>('get_projects'))

  const saveProject = (project: Project) => run(() => call<Project>('save_project', { project }))

  const updateProjectsOrder = (projectIds: string[]) =>
    run(() => call<void>('update_projects_order', { projectIds }))

  /** 项目仪表板统计：单条 IPC 返回全部项目的接口数 + 最近更新接口（替代 N+1）。 */
  const listProjectStats = () => run(() => call<ProjectStat[]>('list_project_stats'))

  /**
   * 项目运行质量聚合：单条 IPC 返回全部项目的场景/用例最近运行结果分布
   * （真实落库数据，无运行为 0，前端显示「未运行」）。quiet 在途去重。
   */
  const listProjectQuality = () =>
    quiet<ProjectQualityStat[]>('list_project_quality')

  /**
   * 仪表板最近活动：单条 IPC 返回全局跨项目最近请求（含项目名/接口名联查，
   * 替代逐项目 list_request_histories 的 N+1）。失败由调用方降级处理。
   */
  const listRecentActivities = (limit?: number) =>
    quiet<RecentActivity[]>('list_recent_activities', { limit })

  /** 读取本地文本文件（拖拽导入：Tauri 拖放只给路径，内容用此命令读取）。 */
  const readTextFile = (path: string) => run(() => call<string>('read_text_file', { path }))

  const deleteProject = (projectId: string) =>
    run(() => call<void>('delete_project', { projectId }))

  async function setActiveProject(projectId: string | null): Promise<Project | null> {
    const project = await run(() => call<Project | null>('set_active_project', { projectId }))
    activeProject.value = project
    return project
  }

  const getActiveProject = () => quiet<Project | null>('get_active_project')

  // ---------- 接口 ----------
  const listEndpoints = (projectId: string) =>
    run(() => call<Endpoint[]>('list_endpoints', { projectId }))

  const listEndpointSummaries = (projectId: string) =>
    run(() => call<EndpointSummary[]>('list_endpoint_summaries', { projectId }))

  const getEndpoint = (endpointId: string) => run(() => call<Endpoint>('get_endpoint', { endpointId }))

  const saveEndpoint = (endpoint: Endpoint) =>
    run(() => call<Endpoint>('save_endpoint', { endpoint }))

  const deleteEndpoint = (endpointId: string) =>
    run(() => call<void>('delete_endpoint', { endpointId }))

  const duplicateEndpoint = (endpointId: string) =>
    run(() => call<Endpoint>('duplicate_endpoint', { endpointId }))

  // ---------- 文件夹 ----------
  const listFolders = (projectId: string) =>
    run(() => call<Folder[]>('list_folders', { projectId }))

  const saveFolder = (folder: Folder) => run(() => call<Folder>('save_folder', { folder }))

  const deleteFolder = (folderId: string) =>
    run(() => call<void>('delete_folder', { folderId }))

  // ---------- cURL 导入 ----------
  const parseCurlCommand = (command: string) =>
    run(() => call<CurlParsed>('parse_curl_command', { command }))

  // ---------- 环境（项目维度） ----------
  const listEnvironments = (projectId: string) =>
    run(() => call<Environment[]>('list_environments', { projectId }))

  const saveEnvironment = (environment: Environment) =>
    run(() => call<Environment>('save_environment', { environment }))

  async function setActiveEnvironment(environmentId: string | null): Promise<Environment | null> {
    const environment = await run(() =>
      call<Environment | null>('set_active_environment', { environmentId }),
    )
    activeEnvironment.value = environment
    return environment
  }

  const getActiveEnvironment = () => quiet<Environment | null>('get_active_environment')

  const deleteEnvironment = (environmentId: string) =>
    run(() => call<void>('delete_environment', { environmentId }))

  /** 导出单个环境；redact=true 时敏感变量值打码（仍可回导，非敏感保持明文）。 */
  const exportEnvironment = (environmentId: string, format: EnvExchangeFormat, redact = false) =>
    run(() => call<ExportedEnv>('export_environment', { environmentId, format, redact }))

  /** 导入环境预览（不落库；自动识别 Miyo / Postman 格式，归属当前项目）。 */
  const importEnvironment = (text: string, projectId: string) =>
    run(() => call<ImportedEnv>('import_environment', { text, projectId }))

  // ---------- 全局变量 ----------
  const getGlobalVariables = () => run(() => call<EnvironmentVariable[]>('get_global_variables'))

  const saveGlobalVariables = (variables: EnvironmentVariable[]) =>
    run(() => call<void>('save_global_variables', { variables }))

  // ---------- 全局参数 ----------
  const getGlobalParams = () => run(() => call<GlobalParam[]>('get_global_params'))

  const saveGlobalParams = (params: GlobalParam[]) =>
    run(() => call<void>('save_global_params', { params }))

  // ---------- 请求执行 ----------
  const executeRequest = (args: ExecuteRequestArgs) =>
    run(() => call<ExecuteResponse>('execute_request', { args }))

  /** 取消一个在途请求（requestId 不存在或已完成时返回 false）。 */
  const cancelRequest = (requestId: string) =>
    call<boolean>('cancel_request', { requestId })

  /**
   * 按 request_id 取被 IPC 预览截断（`body_omitted`）的完整响应正文。
   * Rust 侧仅缓存最近若干条（LRU + TTL），过期 / 未命中返回 null。
   */
  const getResponseBody = (requestId: string) =>
    run(() => call<string | null>('get_response_body', { requestId }))

  // ---------- 响应示例 ----------
  const listExamples = (endpointId: string) =>
    quiet<ResponseExample[]>('list_examples', { endpointId })

  const saveExample = (example: ResponseExample) =>
    run(() => call<ResponseExample>('save_example', { example }))

  const deleteExample = (exampleId: string) =>
    run(() => call<void>('delete_example', { exampleId }))

  // ---------- 请求用例 ----------
  const listRequestExamples = (endpointId: string) =>
    quiet<RequestExample[]>('list_request_examples', { endpointId })

  const saveRequestExample = (example: RequestExample) =>
    run(() => call<RequestExample>('save_request_example', { example }))

  const deleteRequestExample = (exampleId: string) =>
    run(() => call<void>('delete_request_example', { exampleId }))

  // ---------- 测试用例 ----------
  const listTestCases = (requestId: string) =>
    quiet<TestCase[]>('list_test_cases', { requestId })

  const saveTestCase = (testCase: TestCase) =>
    run(() => call<TestCase>('save_test_case', { testCase }))

  const updateTestCaseMeta = (caseId: string, name: string, category: string, folder: string) =>
    run(() => call<void>('update_test_case_meta', { caseId, name, category, folder }))

  /** 批量移动用例到文件夹（空 = 移出分组）。 */
  const setTestCaseFolder = (caseIds: string[], folder: string) =>
    run(() => call<number>('set_test_case_folder', { caseIds, folder }))

  /** 重命名接口下的用例文件夹（整组改名）。 */
  const renameTestCaseFolder = (requestId: string, oldFolder: string, newFolder: string) =>
    run(() => call<number>('rename_test_case_folder', { requestId, oldFolder, newFolder }))

  const updateTestCaseStatus = (caseId: string, status: TestCaseStatus) =>
    run(() => call<void>('update_test_case_status', { caseId, status }))

  const updateTestCaseContent = (
    caseId: string,
    payload: {
      method: HttpMethod
      urlPath: string
      pathVariables: KeyValue[]
      params: KeyValue[]
      headers: KeyValue[]
      bodyType: string
      bodyContent: string
      assertions: ScenarioAssertionRule[]
      extractors: ScenarioExtractRule[]
      auth: AuthSpec | null
      timeoutMs: number | null
      disableCookies: boolean
    },
  ) =>
    run(() =>
      call<void>('update_test_case_content', {
        caseId,
        method: payload.method,
        urlPath: payload.urlPath,
        pathVariables: payload.pathVariables,
        params: payload.params,
        headers: payload.headers,
        bodyType: payload.bodyType,
        bodyContent: payload.bodyContent,
        assertions: payload.assertions,
        extractors: payload.extractors,
        auth: payload.auth,
        timeoutMs: payload.timeoutMs,
        disableCookies: payload.disableCookies,
      }),
    )

  const deleteTestCase = (caseId: string) =>
    run(() => call<void>('delete_test_case', { caseId }))

  // ---------- OAuth2 ----------
  const oauthAuthorize = (auth: AuthSpec) =>
    run(() => call<OAuth2Token>('oauth_authorize', { auth }))

  const oauthAccessToken = (auth: AuthSpec) =>
    run(() => call<string>('oauth_access_token', { auth }))

  /** 非交互式获取令牌（client_credentials / password 模式）。 */
  const oauthFetchToken = (auth: AuthSpec) =>
    run(() => call<OAuth2Token>('oauth_fetch_token', { auth }))

  // ---------- 场景（集成链路测试） ----------
  const listScenarios = (projectId: string) =>
    run(() => call<Scenario[]>('list_scenarios', { projectId }))

  /** 场景库条目（场景 + 最近运行摘要单次 IPC；列表页用，免 N+1）。 */
  const listScenarioSummaries = (projectId: string) =>
    run(() => call<ScenarioLibraryItem[]>('list_scenario_summaries', { projectId }))

  const saveScenario = (scenario: Scenario) =>
    run(() => call<Scenario>('save_scenario', { scenario }))

  const deleteScenario = (id: string) => run(() => call<void>('delete_scenario', { id }))

  // ---------- 场景业务目录（多级文件夹）----------
  const listScenarioFolders = (projectId: string) =>
    run(() => call<ScenarioFolder[]>('list_scenario_folders', { projectId }))

  const saveScenarioFolder = (folder: ScenarioFolder) =>
    run(() => call<ScenarioFolder>('save_scenario_folder', { folder }))

  /** 删除目录：mode = empty（仅空目录）/ keep（场景移到未分类）/ cascade（连场景删除）。 */
  const deleteScenarioFolder = (id: string, mode: ScenarioFolderDeleteMode) =>
    run(() => call<ScenarioFolderDeleteOutcome>('delete_scenario_folder', { id, mode }))

  /** 移动目录（parentId 为 null = 根级；sortOrder 缺省追加到目标同级末尾）。 */
  const moveScenarioFolder = (id: string, parentId: string | null, sortOrder?: number | null) =>
    run(() =>
      call<ScenarioFolder>('move_scenario_folder', {
        id,
        parentId,
        sortOrder: sortOrder ?? null,
      }),
    )

  const reorderScenarioFolders = (projectId: string, ids: string[]) =>
    run(() => call<void>('reorder_scenario_folders', { projectId, ids }))

  /** 批量移动场景到目录（folderId 为 null = 未分类）。 */
  const moveScenarios = (ids: string[], folderId: string | null) =>
    run(() => call<number>('move_scenarios', { ids, folderId }))

  /** 批量追加标签（去重合并，不覆盖已有标签）。 */
  const addScenarioTags = (ids: string[], tags: string[]) =>
    run(() => call<number>('add_scenario_tags', { ids, tags }))

  const setScenariosFavorite = (ids: string[], favorite: boolean) =>
    run(() => call<number>('set_scenarios_favorite', { ids, favorite }))

  const deleteScenarios = (ids: string[]) =>
    run(() => call<number>('delete_scenarios', { ids }))

  /** 同级场景重排（拖拽后按可见顺序写回 sort_order）。 */
  const reorderScenarios = (ids: string[]) =>
    run(() => call<void>('reorder_scenarios', { ids }))

  const runScenario = (args: {
    steps: {
      endpoint: Endpoint
      url: string
      enabled: boolean
      extract: unknown
      assertions: unknown
      condition?: StepCondition | null
      loop?: StepLoop | null
      wait_ms?: number | null
      parallel?: boolean
      retry?: StepRetry | null
    }[]
    environment_id?: string | null
    stop_on_failure: boolean
    run_id: string
    /** 归属场景（提供则后端运行完成后自动落运行历史）。 */
    scenario_id?: string | null
    /** 初始变量（重跑失败步骤：传前次运行的 runtime 快照重建链路上下文）。 */
    initial_vars?: Record<string, string> | null
    /** 生命周期：setup / teardown 步骤（形状同 steps）。 */
    setup?: {
      endpoint: Endpoint
      url: string
      enabled: boolean
      extract: unknown
      assertions: unknown
      retry?: StepRetry | null
    }[]
    teardown?: {
      endpoint: Endpoint
      url: string
      enabled: boolean
      extract: unknown
      assertions: unknown
      retry?: StepRetry | null
    }[]
    /** 自动清理开关（缺省 true）。 */
    teardown_enabled?: boolean
    /** 单次运行变量模板。已有同名键不覆盖。 */
    run_variables?: { name: string; value: string }[]
  }) => run(() => call<ScenarioRunResult>('run_scenario', { args }))

  /**
   * 矩阵运行（数据驱动 / 环境矩阵）：同一场景 × N 行独立执行（每行变量
   * 池隔离），逐行落历史（meta.matrix + groupId），返回逐行汇总。
   */
  const runScenarioMatrix = (args: {
    steps: {
      endpoint: Endpoint
      url: string
      enabled: boolean
      extract: unknown
      assertions: unknown
      condition?: StepCondition | null
      loop?: StepLoop | null
      wait_ms?: number | null
      parallel?: boolean
      retry?: StepRetry | null
    }[]
    setup?: unknown[]
    teardown?: unknown[]
    teardown_enabled?: boolean
    rows: {
      key: string
      label: string
      environment_id?: string | null
      vars?: Record<string, string> | null
    }[]
    stop_on_failure?: boolean
    group_id?: string
    scenario_id?: string | null
    environment_id?: string | null
    /** 单次运行变量模板。行变量已有同名键时不覆盖。 */
    run_variables?: { name: string; value: string }[]
  }) => run(() => call<MatrixRunOutcome>('run_scenario_matrix', { args }))

  /** 导出场景测试报告（HTML / JUnit XML / 统计 JSON）。 */
  const exportScenarioReport = (args: {
    scenarioId: string
    scenarioName: string
    runIds: string[]
    format: 'html' | 'junit_xml' | 'json'
  }) => run(() => call<{ content: string; suggestedName: string }>('export_scenario_report', args))

  const cancelScenarioRun = (runId: string) =>
    run(() => call<boolean>('cancel_scenario_run', { runId }))

  /** 场景运行历史列表（新→旧，默认 20 条；命令层已剥 results/variables 正文）。 */
  const listScenarioRuns = (scenarioId: string, limit?: number) =>
    run(() => call<ScenarioRunSummary[]>('list_scenario_runs', { scenarioId, limit }))

  /** 单条运行历史详情（results 与实时运行同形；不存在返回 null）。 */
  const getScenarioRun = (id: string) =>
    run(() => call<ScenarioRunDetail | null>('get_scenario_run', { id }))

  /** 删除单条运行历史（历史清理）。 */
  const deleteScenarioRun = (runId: string) =>
    run(() => call<boolean>('delete_scenario_run', { runId }))

  /** 清空场景的全部运行历史（返回删除条数）。 */
  const clearScenarioRuns = (scenarioId: string) =>
    run(() => call<number>('clear_scenario_runs', { scenarioId }))

  /** 项目级最近运行摘要（历史面板「全部运行」流；不读大 JSON 列）。 */
  const listRecentScenarioRuns = (projectId: string, limit?: number) =>
    run(() =>
      call<ScenarioRunSummary[]>('list_recent_scenario_runs', { projectId, limit }),
    )

  /** 统一执行历史（筛选 + 分页 + 当前筛选聚合）。 */
  const listRunHistory = (args: RunHistoryArgs) =>
    run(() => call<RunHistoryPage>('list_run_history', { args }))

  /** 执行历史成功率趋势（与历史页同筛选口径；bucket：day / hour）。 */
  const listRunHistoryTrend = (args: RunHistoryArgs, bucket?: 'day' | 'hour') =>
    run(() => call<RunHistoryTrendBucket[]>('run_history_trend', { args, bucket }))

  /** 项目级运行聚合统计（历史面板统计条：总数 / 成功 / 失败 / 取消）。 */
  const projectScenarioRunStats = (projectId: string) =>
    run(() =>
      call<{
        totalRuns: number
        okRuns: number
        failRuns: number
        cancelledRuns: number
      }>('project_scenario_run_stats', { projectId }),
    )

  // ---------- 测试套件与批量执行 ----------
  /** 项目全部套件（含成员；列表页单次 IPC）。 */
  const listTestSuites = (projectId: string) =>
    run(() => call<TestSuiteWithItems[]>('list_test_suites', { projectId }))

  /** 保存套件（整体覆盖写：套件字段 + 成员列表）。 */
  const saveTestSuite = (suite: TestSuite, items: TestSuiteItem[]) =>
    run(() => call<TestSuiteWithItems>('save_test_suite', { suite, items }))

  const deleteTestSuite = (id: string) =>
    run(() => call<void>('delete_test_suite', { id }))

  /** 复制套件（新 id / 新成员 id；名称追加「副本」）。 */
  const duplicateTestSuite = (id: string) =>
    run(() => call<TestSuiteWithItems>('duplicate_test_suite', { id }))

  /** 套件内重排（按传入 id 顺序写回）。 */
  const reorderTestSuiteItems = (suiteId: string, ids: string[]) =>
    run(() => call<void>('reorder_test_suite_items', { suiteId, ids }))

  const setTestSuiteItemEnabled = (itemId: string, enabled: boolean) =>
    run(() => call<void>('set_test_suite_item_enabled', { itemId, enabled }))

  /** 启动批量执行（三个入口统一走同一批次表；返回最终批次详情）。 */
  const runTestBatch = (args: RunTestBatchArgs) =>
    run(() => call<TestBatchDetail>('run_test_batch', { args }))

  /** 恢复执行（暂停 / 中断 / 尚未开始的批次：未完成项重置 pending 后续跑）。 */
  const resumeTestBatch = (batchId: string) =>
    run(() => call<TestBatchDetail>('resume_test_batch', { batchId }))

  /** 暂停（只停止调度尚未开始的后续场景；在途场景跑完当前波次）。 */
  const pauseTestBatch = (batchId: string) =>
    run(() => call<boolean>('pause_test_batch', { batchId }))

  /** 取消整个批次（在途场景协作式取消；未开始项标记 cancelled）。 */
  const cancelTestBatch = (batchId: string) =>
    run(() => call<boolean>('cancel_test_batch', { batchId }))

  /** 项目最近批次列表（新→旧）。 */
  const listTestBatches = (
    projectId: string,
    limit?: number,
    suiteId?: string | null,
    status?: string | null,
    offset?: number,
  ) =>
    run(() =>
      call<TestRunBatch[]>('list_test_batches', { projectId, limit, suiteId, status, offset }),
    )

  /** 批次详情（批次 + 明细）。 */
  const getTestBatch = (id: string) =>
    run(() => call<TestBatchDetail | null>('get_test_batch', { id }))

  const deleteTestBatch = (id: string) =>
    run(() => call<void>('delete_test_batch', { id }))

  /** 启动恢复：把上次进程遗留的未完成批次标记 interrupted（返回标记数量）。 */
  const recoverTestBatches = () =>
    run(() => call<number>('recover_test_batches'))

  // ---------- 代码生成 ----------
  const codegenRender = (args: {
    lang: CodeLang
    method: HttpMethod
    url: string
    headers: KeyValue[]
    body: BodySpec
    auth: AuthSpec
    sanitize?: boolean
  }) => run(() => call<string>('codegen_render', args))

  // ---------- 请求历史 ----------
  const listRequestHistories = (projectId: string, limit?: number, endpointId?: string | null) =>
    quiet<RequestHistory[]>('list_request_histories', { projectId, endpointId, limit })

  const clearRequestHistories = (projectId: string, endpointId?: string | null) =>
    run(() => call<number>('clear_request_histories', { projectId, endpointId }))

  /** 删除单条请求历史（行内删除：敏感记录即时清除）。 */
  const deleteRequestHistory = (id: string) =>
    run(() => call<void>('delete_request_history', { id }))

  // ---------- Mock 服务 ----------
  const mockStart = () => run(() => call<string>('mock_start'))

  const mockStop = () => run(() => call<void>('mock_stop'))

  const mockStopAll = () => run(() => call<void>('mock_stop_all'))

  type MockServiceStatus = {
    address: string | null
    port: number | null
    bind: string
    running_count: number
    lan_fallback: boolean
  }
  const mockStatus = () => quiet<MockServiceStatus>('mock_status')

  const getMockBind = () => run(() => call<string>('get_mock_bind'))

  const setMockBind = (mode: 'loopback' | 'lan') =>
    run(() => call<string>('set_mock_bind', { mode }))

  /** 最近 Mock 请求日志（环形缓冲最近 100 条；服务未运行返回空）。 */
  const mockRequestLogs = () => run(() => call<MockRequestLog[]>('mock_request_logs'))

  /** 清空 Mock 请求日志。 */
  const mockClearLogs = () => run(() => call<void>('mock_clear_logs'))

  /** 热重载 Mock 定义（运行中原子替换路由与模板，无需重启；未运行报错）。 */
  const mockReload = () => run(() => call<number>('mock_reload'))

  // ---------- Mock 规则 ----------
  const listMockRules = (projectId: string) =>
    run(() => call<MockRule[]>('list_mock_rules', { projectId }))

  const saveMockRule = (rule: MockRule) => run(() => call<MockRule>('save_mock_rule', { rule }))

  const deleteMockRule = (ruleId: string) =>
    run(() => call<void>('delete_mock_rule', { ruleId }))

  // ---------- HTTP 设置（全局代理 / 请求超时） ----------
  const getHttpProxy = () => run(() => call<string | null>('get_http_proxy'))

  const setHttpProxy = (proxy: string | null) =>
    run(() => call<void>('set_http_proxy', { proxy }))

  const getHttpTimeoutMs = () => run(() => call<number | null>('get_http_timeout_ms'))

  const setHttpTimeoutMs = (timeoutMs: number) =>
    run(() => call<void>('set_http_timeout_ms', { timeoutMs }))

  // ---------- HTTP 设置（TLS：客户端证书 / 自签放行） ----------
  const getTlsSettings = () => run(() => call<TlsSettings>('get_tls_settings'))

  const setTlsSettings = (args: { identityPath: string | null; acceptInvalidCerts: boolean }) =>
    run(() => call<void>('set_tls_settings', args))

  // ---------- MCP 工具权限 ----------
  const getMcpTools = () => run(() => call<McpToolStatus[]>('get_mcp_tools'))

  const setMcpToolEnabled = (args: { name: string; enabled: boolean }) =>
    run(() => call<void>('set_mcp_tool_enabled', args))

  /** MCP 权限等级矩阵（read/write/execute/network_execute/destructive）。 */
  const getMcpPermissions = () => run(() => call<McpPermissionStatus[]>('get_mcp_permissions'))

  /** 自定义敏感字段规则（脱敏单源；保存后进程内立即生效）。 */
  const getSensitivePatterns = () => run(() => call<string[]>('get_sensitive_patterns'))

  const setSensitivePatterns = (patterns: string[]) =>
    run(() => call<void>('set_sensitive_patterns', { patterns }))

  /**
   * 保存权限等级启用集。启用任一高风险等级（network_execute / destructive）
   * 必须传 acknowledgeHighRisk: true（用户在设置页明确确认后由 UI 传入）。
   */
  const setMcpPermissions = (args: { levels: string[]; acknowledgeHighRisk?: boolean }) =>
    run(() =>
      call<void>('set_mcp_permissions', {
        levels: args.levels,
        acknowledgeHighRisk: args.acknowledgeHighRisk ?? false,
      }))

  // ---------- 自增序列 ----------
  const listSeqCounters = () => run(() => call<SeqCounter[]>('list_seq_counters'))

  const setSeqCounter = (key: string, value: number) =>
    run(() => call<void>('set_seq_counter', { key, value }))

  const deleteSeqCounter = (key: string) =>
    run(() => call<void>('delete_seq_counter', { key }))

  const testHttpProxy = (target?: string | null) =>
    run(() => call<ProxyTestResult>('test_http_proxy', { target: target ?? null }))

  // ---------- MCP / Agent 控制面 ----------
  /** 读取 MCP 启用开关（默认 true）。 */
  const getMcpEnabled = () => quiet<boolean>('get_mcp_enabled')

  /** 设置 MCP 启用：true 启动控制面，false 停止；成功后持久化。 */
  const setMcpEnabled = (enabled: boolean) =>
    run(() => call<void>('set_mcp_enabled', { enabled }))

  /** 读取 MCP 监听起始端口（默认 4110）。 */
  const getMcpPort = () => quiet<number>('get_mcp_port')

  /** 设置 MCP 监听起始端口；运行中会按新端口重启控制面。 */
  const setMcpPort = (port: number) => run(() => call<void>('set_mcp_port', { port }))

  /** 查询控制面运行状态与令牌路径。 */
  const agentStatus = () => quiet<AgentStatusInfo>('agent_status')

  /** 查询本机 AI 客户端与全局 `miyo` Skill 接入状态。 */
  const getAgentIntegrationStatus = () =>
    quiet<AgentIntegrationStatus>('get_agent_integration_status')

  /** 一键写入 AI 客户端全局 MCP 配置与全局 `miyo` Skill。 */
  const installAgentIntegration = (targets: string[]) =>
    run(() => call<AgentIntegrationStatus>('install_agent_integration', { targets }))

  // ---------- 备份/恢复 ----------
  const backupExport = (projectId: string) =>
    run(() => call<BackupExportDoc>('backup_export', { projectId }))

  const backupRestore = (text: string) =>
    run(() => call<BackupSummary>('backup_restore', { text }))

  // ---------- 团队 ----------
  /** 全部团队（含默认团队，恒在首位）。 */
  const listTeams = () => quiet<Team[]>('list_teams', {})

  /** 新建团队。 */
  const createTeam = (name: string) => run(() => call<Team>('create_team', { name }))

  const updateTeam = (team: Team) => run(() => call<Team>('update_team', { team }))

  /** 删除团队：有下属项目时后端拒绝。 */
  const deleteTeam = (teamId: string) => run(() => call<void>('delete_team', { teamId }))

  /** 项目移入团队。 */
  const moveProjectToTeam = (projectId: string, teamId: string) =>
    run(() => call<void>('move_project_to_team', { projectId, teamId }))

  // ---------- 团队同步（快照推/拉：远端绑定团队，推/拉按项目触发） ----------
  /** 团队的同步远端列表。 */
  const syncRemoteList = (teamId: string) =>
    quiet<SyncRemote[]>('sync_remote_list', { teamId })

  /** 新建团队同步远端（config 为 RemoteConfig，含 kind tag）。 */
  const syncRemoteCreate = (teamId: string, config: SyncRemoteConfig) =>
    run(() => call<SyncRemote>('sync_remote_create', { teamId, config }))

  const syncRemoteDelete = (remoteId: string) =>
    run(() => call<void>('sync_remote_delete', { remoteId }))

  /** 推送项目快照到团队远端（推送前自动脱敏凭证）。 */
  const syncPush = (remoteId: string, projectId: string, message?: string) =>
    run(() => call<SyncPushResult>('sync_push', { remoteId, projectId, message }))

  /** 拉取预览：差异 + 远端快照摘要，不改本地。 */
  const syncPullPreview = (remoteId: string, projectId: string) =>
    run(() => call<SyncPullPreview>('sync_pull_preview', { remoteId, projectId }))

  /** 应用拉取：覆盖前自动留档本地快照，再以远端覆盖。 */
  const syncPullApply = (remoteId: string, projectId: string) =>
    run(() => call<SyncPullResult>('sync_pull_apply', { remoteId, projectId }))

  /** 远端项目快照清单（首页导入入口）。 */
  const syncRemoteListProjects = (remoteId: string) =>
    run(() => call<RemoteProjectEntry[]>('sync_remote_list_projects', { remoteId }))

  /** 导入远端项目快照为本地新项目（远端有、本地无）。 */
  const syncImportProject = (remoteId: string, projectId: string) =>
    run(() =>
      call<{ projectId: string; name: string; endpoints: number }>('sync_import_project', {
        remoteId,
        projectId,
      }),
    )

  // ---------- 数据目录（设置页；变更重启后生效） ----------
  const getDataDir = () => run(() => call<string>('get_data_dir', {}))

  const getDefaultDataDir = () => run(() => call<string>('get_default_data_dir', {}))

  const setDataDir = (path: string) => run(() => call<void>('set_data_dir', { path }))

  const resetDataDir = () => run(() => call<void>('reset_data_dir', {}))

  // ---------- 导入导出 ----------
  const importDocument = (text: string) =>
    run(() => call<ImportResult>('import_document', { text }))

  const exportOpenapi = (projectId: string, redact = true) =>
    run(() => call<string>('export_openapi', { projectId, redact }))

  /** 多格式文档导出：endpointId 为 null 时导出整个项目。 */
  const exportDocs = (args: {
    projectId?: string
    endpointId?: string | null
    format: ExportFormat
    redact?: boolean
  }) => run(() => call<ExportedDoc>('export_docs', args))

  /** 导出测试用例为冒烟测试文档：endpointId 为 null 时导出整个项目；includeResults 附带运行结果，runResults 为前端内存态运行元信息。 */
  const exportSmokeDocs = (args: {
    projectId?: string
    endpointId?: string | null
    includeResults: boolean
    runResults?: Record<string, { status: number; durationMs: number }>
    redact?: boolean
  }) => run(() => call<ExportedDoc>('export_smoke_docs', args))

  /** 写入磁盘（路径来自原生保存框）。 */
  const writeTextFile = (path: string, contents: string) =>
    run(() => call<void>('save_text_file', { path, contents }))

  // ---------- 测试 / 压测 ----------
  const testEndpoint = (args: {
    endpoint: Endpoint
    url: string
    environment_id: string | null
    /** 测试用例 ID（提供后本次运行落执行历史并回写摘要）。 */
    case_id?: string | null
    /** 运行标识（提供后可 cancelTestEndpoint 中止）。 */
    run_id?: string | null
  }) => run(() => call<EndpointResult>('test_endpoint', { args }))

  const loadTest = (args: {
    url: string
    method: HttpMethod
    spec: RequestSpec
    environment_id: string | null
    concurrency: number
    total: number
    /** 调度模式（缺省 = 固定总量）。 */
    schedule?: LoadSchedule | null
    /** 错误率熔断阈值（0-1；缺省不熔断）。 */
    max_error_rate?: number | null
    run_id?: string | null
  }) => run(() => call<LoadResult>('load_test', { args }))

  /** 取消在途压测（run_id 不存在或已完成时返回 false）。 */
  const cancelLoadTest = (runId: string) =>
    call<boolean>('cancel_load_test', { runId })

  /** 集合测试：一次 IPC 跑完整个集合（后端并发 + 可取消 + 进度事件）。 */
  const testCollection = (args: {
    items: Array<{ endpoint: Endpoint; url: string; spec: RequestSpec; case_id?: string | null }>
    environment_id: string | null
    concurrency?: number | null
    run_id?: string | null
  }) => run(() => call<CollectionResult>('test_collection', { args }))

  /** 取消在途集合测试（run_id 不存在或已完成时返回 false）。 */
  const cancelTestCollection = (runId: string) =>
    call<boolean>('cancel_test_collection', { runId })

  /** 取消在途的单接口 / 用例测试（run_id 不存在或已完成时返回 false）。 */
  const cancelTestEndpoint = (runId: string) =>
    quiet<boolean>('cancel_test_endpoint', { runId })

  /** 拖拽排序：按展示顺序写回组内 sort_order。 */
  const reorderTestCases = (caseIds: string[]) =>
    run(() => call<void>('reorder_test_cases', { caseIds }))

  /** 用例执行历史摘要（新→旧；不含 results_json，详情走 getTestCaseRun）。 */
  const listTestCaseRuns = (caseId: string, limit?: number) =>
    run(() => call<TestCaseRunSummary[]>('list_test_case_runs', { caseId, limit: limit ?? null }))

  /** 单条执行历史详情。 */
  const getTestCaseRun = (runId: string) =>
    run(() => call<TestCaseRun | null>('get_test_case_run', { runId }))

  /** 删除单条执行历史。 */
  const deleteTestCaseRun = (runId: string) =>
    run(() => call<boolean>('delete_test_case_run', { runId }))

  // ---------- Cookie 管理 ----------
  /** 列出 Jar 中的 Cookie（domain 为空返回全部；否则子串过滤域名）。 */
  const cookieList = (domain?: string | null) =>
    quiet<CookieEntry[]>('cookie_list', { domain: domain ?? null })

  /** 清理 Cookie（domain 为空=全部；否则精确域 + 子域）。返回删除条数。 */
  const cookieClear = (domain?: string | null) =>
    run(() => call<number>('cookie_clear', { domain: domain ?? null }))

  // ---------- 日志查看 ----------
  /** 列出日志文件（最新在前）。 */
  const logFiles = () => quiet<LogFile[]>('log_files')

  /** 读取日志尾部（默认 300 行，上限 2000 行）。 */
  const logTail = (file?: string | null, lines?: number | null) =>
    quiet<string>('log_tail', { file: file ?? null, lines: lines ?? null })

  /** 日志目录绝对路径（供「打开目录」）。 */
  const logDirPath = () => quiet<string>('log_dir_path')

  /** 读取日志保留天数（默认 14）。 */
  const getLogRetentionDays = () => quiet<number>('get_log_retention_days')

  /** 设置日志保留天数（1~365），后端立即按新规则清理一次。 */
  const setLogRetentionDays = (days: number) =>
    quiet<void>('set_log_retention_days', { days })

  // ---------- 实时调试（WebSocket / SSE） ----------
  /** 建立 WS 连接：返回 connection_id，后续事件经 `miyo:ws-event` 推送。 */
  const wsConnect = (args: {
    connection_id?: string | null
    url: string
    headers?: Record<string, string>
    subprotocols?: string[]
    auto_reconnect?: boolean
  }) => run(() => call<string>('ws_connect', { args }))

  /** 发送 WS 帧（binary/ping 的 payload 为 base64）。 */
  const wsSend = (args: { connection_id: string; frame: string; payload: string }) =>
    call<void>('ws_send', { args })

  /** 断开 WS 连接（不存在时返回 false）。 */
  const wsDisconnect = (connectionId: string) =>
    call<boolean>('ws_disconnect', { connectionId })

  /** 订阅 SSE：返回 connection_id，原始文本块经 `miyo:sse-event` 推送。 */
  const sseConnect = (args: {
    connection_id?: string | null
    url: string
    headers?: Record<string, string>
    last_event_id?: string | null
  }) => run(() => call<string>('sse_connect', { args }))

  /** 取消 SSE 订阅（不存在时返回 false）。 */
  const sseDisconnect = (connectionId: string) =>
    call<boolean>('sse_disconnect', { connectionId })

  // ---------- gRPC 调试 ----------
  /** 服务目录：proto 文件编译（免连服务器）或服务端反射。 */
  const grpcListServices = (args: {
    address: string
    use_tls?: boolean
    metadata?: KeyValue[]
    proto_ids?: string[]
    project_id?: string | null
    environment_id?: string | null
    force_reload?: boolean
  }) => run(() => call<ServiceCatalog>('grpc_list_services', { args }))

  /** gRPC 调用：unary 直返响应；服务端流转 stream_id（消息经 miyo:grpc-event 推送）。 */
  const grpcInvoke = (args: GrpcInvokeArgs) =>
    run(() => call<GrpcInvokeResult>('grpc_invoke', { args }))

  /** 关闭服务端流（不存在或已结束时返回 false）。 */
  const grpcStreamClose = (streamId: string) =>
    call<boolean>('grpc_stream_close', { streamId })

  /** 项目级 proto 文件列表。 */
  const grpcListProtoFiles = (projectId: string) =>
    quiet<ProtoFile[]>('grpc_list_proto_files', { projectId })

  /** 批量保存 proto 文件（upsert），返回保存后的完整列表。 */
  const grpcSaveProtoFiles = (projectId: string, files: Array<{ id?: string | null; name: string; content: string }>) =>
    run(() => call<ProtoFile[]>('grpc_save_proto_files', { projectId, files }))

  /** 删除 proto 文件。 */
  const grpcDeleteProtoFile = (protoId: string) =>
    run(() => call<void>('grpc_delete_proto_file', { protoId }))

  return {
    pending,
    activeProject,
    activeEnvironment,
    getProjects,
    saveProject,
    updateProjectsOrder,
    listProjectStats,
    listProjectQuality,
    readTextFile,
    deleteProject,
    setActiveProject,
    getActiveProject,
    listEndpoints,
    listEndpointSummaries,
    getEndpoint,
    saveEndpoint,
    deleteEndpoint,
    duplicateEndpoint,
    listFolders,
    saveFolder,
    deleteFolder,
    parseCurlCommand,
    listEnvironments,
    saveEnvironment,
    setActiveEnvironment,
    getActiveEnvironment,
    deleteEnvironment,
    exportEnvironment,
    importEnvironment,
    getGlobalVariables,
    saveGlobalVariables,
    getGlobalParams,
    saveGlobalParams,
    executeRequest,
    cancelRequest,
    getResponseBody,
    listExamples,
    saveExample,
    deleteExample,
    listRequestExamples,
    saveRequestExample,
    deleteRequestExample,
    listTestCases,
    saveTestCase,
    updateTestCaseMeta,
    setTestCaseFolder,
    renameTestCaseFolder,
    updateTestCaseStatus,
    updateTestCaseContent,
    deleteTestCase,
    oauthAuthorize,
    oauthAccessToken,
    oauthFetchToken,
    listScenarios,
    listScenarioSummaries,
    saveScenario,
    deleteScenario,
    listScenarioFolders,
    saveScenarioFolder,
    deleteScenarioFolder,
    moveScenarioFolder,
    reorderScenarioFolders,
    moveScenarios,
    addScenarioTags,
    setScenariosFavorite,
    deleteScenarios,
    reorderScenarios,
    runScenario,
    runScenarioMatrix,
    exportScenarioReport,
    cancelScenarioRun,
    listScenarioRuns,
    getScenarioRun,
    deleteScenarioRun,
    clearScenarioRuns,
    listRecentScenarioRuns,
    projectScenarioRunStats,
    listRunHistory,
    listRunHistoryTrend,
    listTestSuites,
    saveTestSuite,
    deleteTestSuite,
    duplicateTestSuite,
    reorderTestSuiteItems,
    setTestSuiteItemEnabled,
    runTestBatch,
    resumeTestBatch,
    pauseTestBatch,
    cancelTestBatch,
    listTestBatches,
    getTestBatch,
    deleteTestBatch,
    recoverTestBatches,
    codegenRender,
    listRequestHistories,
    listRecentActivities,
    clearRequestHistories,
    deleteRequestHistory,
    mockStart,
    mockStop,
    mockStopAll,
    mockStatus,
    getMockBind,
    setMockBind,
    mockRequestLogs,
    mockClearLogs,
    mockReload,
    listMockRules,
    saveMockRule,
    deleteMockRule,
    getHttpProxy,
    setHttpProxy,
    getTlsSettings,
    setTlsSettings,
    getMcpTools,
    setMcpToolEnabled,
    getMcpPermissions,
    setMcpPermissions,
    getSensitivePatterns,
    setSensitivePatterns,
    getHttpTimeoutMs,
    setHttpTimeoutMs,
    listSeqCounters,
    setSeqCounter,
    deleteSeqCounter,
    testHttpProxy,
    getMcpEnabled,
    setMcpEnabled,
    getMcpPort,
    setMcpPort,
    agentStatus,
    getAgentIntegrationStatus,
    installAgentIntegration,
    backupExport,
    backupRestore,
    listTeams,
    createTeam,
    updateTeam,
    deleteTeam,
    moveProjectToTeam,
    syncRemoteList,
    syncRemoteCreate,
    syncRemoteDelete,
    syncPush,
    syncPullPreview,
    syncPullApply,
    syncRemoteListProjects,
    syncImportProject,
    getDataDir,
    getDefaultDataDir,
    setDataDir,
    resetDataDir,
    importDocument,
    exportOpenapi,
    exportDocs,
    exportSmokeDocs,
    writeTextFile,
    testEndpoint,
    joinPath,
    loadTest,
    cancelLoadTest,
    testCollection,
    cancelTestCollection,
    cancelTestEndpoint,
    reorderTestCases,
    listTestCaseRuns,
    getTestCaseRun,
    deleteTestCaseRun,
    cookieList,
    cookieClear,
    logFiles,
    logTail,
    logDirPath,
    getLogRetentionDays,
    setLogRetentionDays,
    wsConnect,
    wsSend,
    wsDisconnect,
    sseConnect,
    sseDisconnect,
    grpcListServices,
    grpcInvoke,
    grpcStreamClose,
    grpcListProtoFiles,
    grpcSaveProtoFiles,
    grpcDeleteProtoFile,

  // ---------- AI 测试中心 ----------
  async getAiSettings(): Promise<AiSettingsView> {
    return invoke('plugin:miyo|get_ai_settings')
  },
  async setAiSettings(args: import('@/types/miyoApi').SetAiSettingsArgs): Promise<void> {
    await invoke('plugin:miyo|set_ai_settings', { args })
  },
  async aiTestConnection(): Promise<void> {
    await invoke('plugin:miyo|ai_test_connection')
  },
  async aiListSessions(projectId: string): Promise<AiSessionView[]> {
    return invoke('plugin:miyo|ai_list_sessions', { projectId })
  },
  async aiGetSession(sessionId: string): Promise<AiMessageView[]> {
    return invoke('plugin:miyo|ai_get_session', { sessionId })
  },
  async aiGetSessionPage(args: {
    projectId: string
    sessionId: string
    beforeSeq?: number | null
    afterSeq?: number | null
    limit?: number
  }): Promise<AiMessagePage> {
    return invoke('plugin:miyo|ai_get_session_page', args)
  },
  async aiDeleteSession(sessionId: string): Promise<void> {
    await invoke('plugin:miyo|ai_delete_session', { sessionId })
  },
  async aiChatSend(args: {
    sessionId: string
    message: string
    projectId?: string | null
    locale?: string | null
  }): Promise<void> {
    await invoke('plugin:miyo|ai_chat_send', {
      sessionId: args.sessionId,
      message: args.message,
      projectId: args.projectId ?? null,
      locale: args.locale ?? null,
    })
  },
  async aiChatApprove(sessionId: string, callId: string, approved: boolean): Promise<void> {
    await invoke('plugin:miyo|ai_chat_approve', { sessionId, callId, approved })
  },
  async aiChatCancel(sessionId: string): Promise<void> {
    await invoke('plugin:miyo|ai_chat_cancel', { sessionId })
  },
  async aiAnalyzeDependencies(projectId: string): Promise<DependencyReport> {
    return invoke('plugin:miyo|ai_analyze_dependencies', { projectId })
  },
  async aiAnalyzeCoverage(projectId: string): Promise<CoverageReport> {
    return invoke('plugin:miyo|ai_analyze_coverage', { projectId })
  },
  async aiGenerateTestCaseDrafts(endpointId: string): Promise<TestCaseDraft[]> {
    return invoke('plugin:miyo|ai_generate_test_case_drafts', { endpointId })
  },
  async aiGenerateScenarioDraft(draft: Record<string, unknown>): Promise<ScenarioDraftResult> {
    return invoke('plugin:miyo|ai_generate_scenario_draft', { draft })
  },
  async aiProposeFix(runId: string, notes?: string | null): Promise<FixProposal> {
    return invoke('plugin:miyo|ai_propose_fix', { runId, notes: notes ?? null })
  },
  async aiSaveScenarioDraft(args: {
    scenarioId?: string
    base: unknown
    draft: unknown
    summary?: string | null
    source?: string | null
  }): Promise<string> {
    // 命令参数为平铺 camelCase（此前误用 { args } 包装导致参数全部丢失）。
    return invoke('plugin:miyo|ai_save_scenario_draft', {
      scenarioId: args.scenarioId ?? null,
      base: args.base,
      draft: args.draft,
      summary: args.summary ?? null,
      source: args.source ?? null,
    })
  },
  async aiListScenarioDrafts(scenarioId: string, limit?: number): Promise<ScenarioDraftView[]> {
    return invoke('plugin:miyo|ai_list_scenario_drafts', { scenarioId, limit: limit ?? 20 })
  },
  async aiApplyScenarioDraft(draftId: string): Promise<void> {
    await invoke('plugin:miyo|ai_apply_scenario_draft', { draftId })
  },
  async aiRevertScenarioDraft(draftId: string): Promise<void> {
    await invoke('plugin:miyo|ai_revert_scenario_draft', { draftId })
  },

  // ---------- Java 方法实时调试 ----------
  listJavaProjects(projectId?: string | null): Promise<JavaDebugProject[]> {
    return run(() => call<JavaDebugProject[]>('list_java_projects', { projectId }))
  },
  saveJavaProject(project: JavaDebugProject): Promise<JavaDebugProject> {
    return run(() => call<JavaDebugProject>('save_java_project', { project }))
  },
  async deleteJavaProject(id: string): Promise<void> {
    await run(() => call<void>('delete_java_project', { id }))
  },
  javaTestConnection(id: string): Promise<JavaRuntimeInfo> {
    return run(() => call<JavaRuntimeInfo>('java_test_connection', { id }))
  },
  /** 扫描本机正在运行的 Java Debug Runtime（注册目录 + 端口指纹探测）。 */
  javaDiscoverLocal(): Promise<JavaDiscoveredRuntime[]> {
    return run(() => call<JavaDiscoveredRuntime[]>('java_discover_local', {}))
  },
  /** 保存前直连探测：地址 + token 握手，不落库。 */
  javaProbeEndpoint(endpoint: string, token?: string): Promise<JavaRuntimeInfo> {
    return run(() => call<JavaRuntimeInfo>('java_probe_endpoint', { endpoint, token }))
  },
  javaListClasses(id: string, search?: string): Promise<JavaClassInfo[]> {
    return quiet<JavaClassInfo[]>('java_list_classes', { id, search })
  },
  javaListMethods(id: string, className: string): Promise<JavaMethodInfo[]> {
    return quiet<JavaMethodInfo[]>('java_list_methods', { id, className })
  },
  javaInvoke(
    id: string,
    args: { methodId: string; arguments: unknown; timeoutMs?: number; methodSignature?: string },
  ): Promise<JavaInvokeResponse> {
    return run(() => call<JavaInvokeResponse>('java_invoke', { id, args }))
  },
  javaCancelInvocation(id: string, invocationId: string): Promise<boolean> {
    return run(() => call<boolean>('java_cancel_invocation', { id, invocationId }))
  },
  listJavaHistory(id: string, limit?: number): Promise<JavaInvocationRecord[]> {
    return quiet<JavaInvocationRecord[]>('list_java_history', { id, limit: limit ?? 100 })
  },
  getJavaInvocation(invocationId: string): Promise<JavaInvocationRecord> {
    return quiet<JavaInvocationRecord>('get_java_invocation', { invocationId })
  },
  async deleteJavaInvocation(invocationId: string): Promise<void> {
    await run(() => call<void>('delete_java_invocation', { invocationId }))
  },
  async clearJavaHistory(id: string): Promise<void> {
    await run(() => call<void>('clear_java_history', { id }))
  },

  // ---- Java Debug 2.0：本地 JVM Attach（miyo-java-attach） ----
  /** 发现本机 Java 进程（OS 扫描 + Attach listener 交叉 + 脱敏）。 */
  javaDiscoverProcesses(): Promise<JavaProcessListSummary> {
    return quiet<JavaProcessListSummary>('java_discover_processes', {})
  },
  /** 手动 pid 探测（attach 前可达性确认）。 */
  javaProbePid(pid: number): Promise<JavaProcessInfo> {
    return run(() => call<JavaProcessInfo>('java_probe_pid', { pid }))
  },
  /** attach 目标进程（高危：注入 Agent——UI 必须二次确认后调用）。 */
  javaAttachProcess(pid: number): Promise<JavaAttachSessionSnapshot> {
    return run(() => call<JavaAttachSessionSnapshot>('java_attach_process', { pid }))
  },
  /** 断开连接（Agent 服务继续运行）。 */
  async javaDetachProcess(pid: number): Promise<void> {
    await run(() => call<void>('java_detach_process', { pid }))
  },
  /** 卸载 Agent（agent.stop；类不可卸载——诚实语义）。 */
  async javaUnloadAgent(pid: number): Promise<void> {
    await run(() => call<void>('java_unload_agent', { pid }))
  },
  /** 全部 attach 会话快照。 */
  javaAttachSessions(): Promise<JavaAttachSessionSnapshot[]> {
    return quiet<JavaAttachSessionSnapshot[]>('java_attach_sessions', {})
  },
  /** Agent 状态。 */
  javaAgentStatus(pid: number): Promise<Record<string, unknown>> {
    return quiet<Record<string, unknown>>('java_agent_status', { pid })
  },
  /** Spring 支持状态（上下文发现 + 分级）。 */
  javaAgentSpringStatus(pid: number): Promise<JavaSpringStatus> {
    return quiet<JavaSpringStatus>('java_agent_spring_status', { pid })
  },
  /** 已加载类清单（搜索 / 分页；JDK 内部类默认排除）。 */
  javaAgentClasses(
    pid: number,
    search?: string,
    includeJdk?: boolean,
    limit?: number,
    offset?: number,
    options?: {
      category?: string
      packagePrefix?: string
      includeDependencies?: boolean
      businessPackages?: string
    },
  ): Promise<JavaClassListResponse> {
    return quiet<JavaClassListResponse>('java_agent_classes', {
      pid,
      search,
      includeJdk,
      limit,
      offset,
      category: options?.category,
      packagePrefix: options?.packagePrefix,
      includeDependencies: options?.includeDependencies,
      businessPackages: options?.businessPackages,
    })
  },
  /** 类分类统计（业务 / Bean / 依赖 / JDK / 未识别 + 分类证据）。 */
  javaAgentClassesStats(
    pid: number,
    businessPackages?: string,
  ): Promise<{
    stats: JavaClassStats
    launch: Record<string, unknown>
    loaded_class_count: number
  }> {
    return quiet('java_agent_classes_stats', { pid, businessPackages })
  },
  /** 全量重建类索引（业务包前缀变更后让分类按新配置重算）。 */
  javaAgentClassesReindex(
    pid: number,
    businessPackages?: string,
  ): Promise<{ refresh: Record<string, number>; stats: JavaClassStats }> {
    return quiet('java_agent_classes_reindex', { pid, businessPackages })
  },
  /** 类详情（含类型结构 schema：字段 / 枚举常量 / 构造器 / 适配器）。 */
  javaAgentClassDetail(
    pid: number,
    className: string,
  ): Promise<{ schema?: JavaTypeSchema } & Record<string, unknown>> {
    return quiet<{ schema?: JavaTypeSchema } & Record<string, unknown>>(
      'java_agent_class_detail',
      { pid, class: className },
    )
  },
  /** 类方法清单（风险分级 + 实例解析提示）。 */
  javaAgentMethods(
    pid: number,
    className: string,
  ): Promise<{
    class_name: string
    methods: JavaAgentMethodInfo[]
    can_instantiate: boolean
    proxy: boolean
    constructors?: JavaAgentConstructorInfo[]
    param_adapters?: JavaAgentParamAdapterInfo[]
    is_interface?: boolean
    is_abstract?: boolean
    is_enum?: boolean
  }> {
    return quiet('java_agent_methods', { pid, class: className })
  },
  /** Spring Bean 清单。 */
  javaAgentBeans(
    pid: number,
    search?: string,
    contextId?: string,
    limit?: number,
  ): Promise<{ context_id: string; context_class: string; total: number; returned: number; items: JavaBeanInfo[] }> {
    return quiet('java_agent_beans', { pid, search, contextId, limit })
  },
  /** Agent 方法调用（历史 / 审计与 v1 同链路）。
   *
   *  `args` 的字段名用**驼峰**：Rust 侧 `JavaAgentInvokeArgs` 带
   *  `#[serde(rename_all = "camelCase")]`（命令层的 rename_all 只作用于顶层
   *  参数，不下渗结构体字段）。曾因结构体缺该属性，调用直接报
   *  `missing field 'method_id'`。
   *
   *  `instance` 里的 Bean 名按 agent 协议写 `bean_name`（`InvocationEngine` 读的是
   *  snake_case），这里同时接受 `beanName` 并在发送前归一。
   */
  javaAgentInvoke(
    pid: number,
    args: {
      methodId: string
      class: string
      method: string
      paramTypes?: string[]
      arguments: unknown
      instance?: {
        kind: 'static' | 'bean' | 'new'
        beanName?: string
        bean_name?: string
        consent?: boolean
        /** 新建实例的构造参数（JSON 数组）与精确构造器形参类型表。 */
        constructor_args?: unknown[]
        constructor_param_types?: string[]
      }
      timeoutMs?: number
      methodSignature?: string
    },
  ): Promise<JavaAgentInvokeResponse> {
    // instance.bean_name：agent 侧按 snake_case 读取；前端两种写法都接受
    const instance = args.instance
      ? {
          ...args.instance,
          bean_name: args.instance.bean_name ?? args.instance.beanName,
        }
      : undefined
    return run(() => call<JavaAgentInvokeResponse>('java_agent_invoke', { pid, args: { ...args, instance } }))
  },
  /** 取消在途调用（协作式中断）。 */
  javaAgentCancel(pid: number, invocationId: string): Promise<Record<string, unknown>> {
    return quiet<Record<string, unknown>>('java_agent_cancel', { pid, invocationId })
  },

  // ---- Java 项目级资产（目录 + 已保存方法） ----
  listJavaFolders(projectId: string): Promise<JavaFolder[]> {
    return quiet<JavaFolder[]>('list_java_folders', { projectId })
  },
  saveJavaFolder(folder: JavaFolder): Promise<JavaFolder> {
    return run(() => call<JavaFolder>('save_java_folder', { folder }))
  },
  async deleteJavaFolder(id: string): Promise<void> {
    await run(() => call<void>('delete_java_folder', { id }))
  },
  async applyJavaTreeOrder(
    projectId: string,
    folderPatches: JavaFolderOrderPatch[],
    methodPatches: JavaMethodOrderPatch[],
  ): Promise<void> {
    await run(() =>
      call<void>('apply_java_tree_order', { projectId, folderPatches, methodPatches }),
    )
  },
  listSavedJavaMethods(projectId: string): Promise<SavedJavaMethod[]> {
    return quiet<SavedJavaMethod[]>('list_saved_java_methods', { projectId })
  },
  getSavedJavaMethod(id: string): Promise<SavedJavaMethod> {
    return quiet<SavedJavaMethod>('get_saved_java_method', { id })
  },
  saveSavedJavaMethod(method: SavedJavaMethod): Promise<SavedJavaMethod> {
    return run(() => call<SavedJavaMethod>('save_saved_java_method', { method }))
  },
  async deleteSavedJavaMethod(id: string): Promise<void> {
    await run(() => call<void>('delete_saved_java_method', { id }))
  },
  listSavedJavaMethodHistory(savedMethodId: string, limit?: number): Promise<JavaInvocationRecord[]> {
    return quiet<JavaInvocationRecord[]>('list_saved_java_method_history', {
      savedMethodId,
      limit: limit ?? 50,
    })
  },
  runSavedJavaMethod(id: string, args?: RunSavedJavaMethodArgs): Promise<JavaInvokeResponse> {
    return run(() => call<JavaInvokeResponse>('run_saved_java_method', { id, args: args ?? {} }))
  },
  }
}

/** 供 provide/inject 或 store 使用的 Api 类型。 */
export type MiyoApi = ReturnType<typeof useMiyoApi>
