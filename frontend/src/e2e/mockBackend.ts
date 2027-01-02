/**
 * Playwright E2E 的内存后端。
 *
 * 只在 e2e 模式的 Vite 别名下替换 @tauri-apps/api/core：前端仍走真实的
 * useMiyoApi / store / 组件链路，只是 IPC 落到这里。命令名与参数形状保持
 * 与 Rust 侧一致，避免测试绕过生产的数据流。
 */
import { emitSync } from './mockEvent'

type Any = Record<string, any>

const STORAGE_KEY = 'miyo-e2e-backend-v1'
const now = () => new Date().toISOString()
const uid = (p: string) => `${p}_${Math.random().toString(36).slice(2, 10)}`

/** 延迟执行的场景运行：供取消 / 中止测试使用。 */
const pendingScenarioRuns = new Map<string, { run: Any; timer: ReturnType<typeof setTimeout>; resolve: (v: any) => void }>()
/** 延迟完成的批次运行：供暂停 / 恢复 / 取消测试使用。 */
const pendingBatches = new Map<string, { timer: ReturnType<typeof setTimeout>; complete: () => void }>()

interface State {
  projects: Any[]
  teams: Any[]
  endpoints: Any[]
  folders: Any[]
  environments: Any[]
  globalVariables: Any[]
  globalParams: Any[]
  histories: Any[]
  scenarios: Any[]
  scenarioFolders: Any[]
  scenarioRuns: Any[]
  suites: Any[]
  batches: Any[]
  testCases: Any[]
  testCaseRuns: Any[]
  aiSessions: Any[]
  aiSettings: Any
  aiDrafts: Any[]
  plugins: Any[]
  mockRules: Any[]
  mockRunning: boolean
  mockPort: number
  activeProjectId: string | null
  activeEnvironmentIds: Record<string, string | null>
  calls: string[]
}

function emptyState(): State {
  return {
    projects: [],
    teams: [],
    endpoints: [],
    folders: [],
    environments: [],
    globalVariables: [],
    globalParams: [],
    histories: [],
    scenarios: [],
    scenarioFolders: [],
    scenarioRuns: [],
    suites: [],
    batches: [],
    testCases: [],
    testCaseRuns: [],
    aiSessions: [],
    aiSettings: { baseUrl: '', apiKey: '', model: '', temperature: null, maxTokens: null },
    aiDrafts: [],
    plugins: [
      {
        id: 'com.miyo.java-debug',
        kind: 'ui',
        version: '0.1.0',
        state: 'enabled',
        source: 'builtin',
        manifest: {
          id: 'com.miyo.java-debug',
          name: 'Java 方法调试',
          description: 'Java 方法实时调试',
          version: '0.1.0',
          permissions: [],
          platforms: ['macos-arm64', 'macos-x64', 'linux-x64', 'windows-x64'],
          authors: ['Miyo'],
          nav: [{ id: 'java-debug', label: 'Java 方法调试', route: '/p/com-miyo-java-debug' }],
        },
        integrity: null,
        signed: true,
        granted_permissions: [],
        install_path: null,
        error: null,
        installed_at: now(),
        updated_at: now(),
        enabled: true,
        files_verified: false,
        last_verified_at: null,
      },
    ],
    mockRules: [],
    mockRunning: false,
    mockPort: 4010,
    activeProjectId: null,
    activeEnvironmentIds: {},
    calls: [],
  }
}

function load(): State {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (!raw) return emptyState()
    return { ...emptyState(), ...(JSON.parse(raw) as Any) }
  } catch {
    return emptyState()
  }
}

let state: State = load()

function persist(): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state))
  } catch {
    // ignore quota errors in tests
  }
}

function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T
}

function defaultRequestSpec() {
  return {
    params: [],
    headers: [],
    path_variables: [],
    auth: { type: 'none' },
    body: { mode: 'none' },
    active_tab: null,
    timeout_ms: null,
    follow_redirects: true,
    tests: null,
    disable_cookies: false,
    body_docs: {},
  }
}

function makeProject(name: string, ident?: string): Any {
  return {
    id: ident ?? uid('proj'),
    name,
    description: '',
    variables: {},
    team_id: null,
    mock_port: null,
    created_at: now(),
    updated_at: now(),
  }
}

function makeEndpoint(projectId: string, name: string, path = '/hello', method = 'GET'): Any {
  return {
    id: uid('ep'),
    project_id: projectId,
    folder_id: null,
    name,
    method,
    path,
    description: '',
    status: 'designing',
    sort_order: state.endpoints.length,
    request: defaultRequestSpec(),
    created_at: now(),
    updated_at: now(),
  }
}

function makeEnvironment(projectId: string, name: string, baseUrl = 'http://localhost:8080'): Any {
  return {
    id: uid('env'),
    project_id: projectId,
    name,
    base_url: baseUrl,
    variables: [],
    created_at: now(),
    updated_at: now(),
  }
}

function listResponse<T>(list: T[]): T[] {
  return clone(list)
}

function recordHistory(args: {
  projectId: string
  endpointId: string | null
  method: string
  url: string
  status: number | null
  durationMs: number | null
}): Any {
  const h = {
    id: uid('hist'),
    project_id: args.projectId,
    endpoint_id: args.endpointId,
    method: args.method,
    url: args.url,
    status: args.status,
    duration_ms: args.durationMs,
    request_summary_json: JSON.stringify({ url: args.url, method: args.method }),
    response_summary_json: JSON.stringify({ status: args.status }),
    created_at: now(),
  }
  state.histories.unshift(h)
  return h
}


function recentActivities(limit = 6): Any[] {
  return clone(
    state.histories
      .slice()
      .sort((a, b) => String(b.created_at ?? '').localeCompare(String(a.created_at ?? '')))
      .slice(0, limit)
      .map((h) => {
        const p = state.projects.find((x) => x.id === h.project_id)
        const ep = state.endpoints.find((x) => x.id === h.endpoint_id)
        return {
          id: h.id,
          project_id: h.project_id,
          project_name: p?.name ?? h.project_id,
          endpoint_id: h.endpoint_id ?? null,
          endpoint_name: ep?.name ?? null,
          method: h.method ?? 'GET',
          url: h.url ?? '',
          status: h.status ?? null,
          duration_ms: h.duration_ms ?? null,
          created_at: h.created_at ?? now(),
        }
      }),
  )
}

function runScenarioExecution(scenario: Any, environmentId: string | null): Any {
  const results: Any[] = []
  const variables: Record<string, string> = {}
  const steps = (scenario.steps ?? []) as Any[]
  let failed = false
  let idx = 0
  for (const step of steps) {
    if (failed) break
    const ep = state.endpoints.find((e) => e.id === step.endpoint_id)
    const name = ep?.name ?? step.name ?? `step-${idx + 1}`
    const method = ep?.method ?? 'GET'
    const path = ep?.path ?? '/'
    const extracted: Record<string, string> = {}
    const extractRules = Array.isArray(step.extract) ? step.extract : []
    for (const rule of extractRules) {
      const target = String(rule.name ?? rule.variable ?? 'token')
      extracted[target] = `value-for-${target}-${idx + 1}`
      variables[target] = extracted[target]
    }
    const pass = scenario.__failStep === undefined || scenario.__failStep !== idx
    const status = pass ? 200 : 500
    results.push({
      endpoint_id: ep?.id ?? null,
      endpoint_name: name,
      method,
      path,
      ok: pass,
      status,
      duration_ms: 12 + idx,
      request_error: null,
      outcomes: [],
      extracted,
      url: `${state.environments.find((e) => e.id === environmentId)?.base_url ?? 'http://localhost'}${path}`,
      step_index: idx,
      step_status: pass ? 'success' : 'failed',
      response: {
        status,
        headers: [['content-type', 'application/json']],
        body: JSON.stringify({ ok: pass, step: idx }),
        content_type: 'application/json',
        duration_ms: 12 + idx,
        size_bytes: 24,
        truncated: false,
      },
    })
    if (!pass) failed = true
    idx++
  }
  const status = failed ? 'failed' : 'ok'
  const runId = uid('run')
  const startedAt = now()
  const run = {
    id: runId,
    scenario_id: scenario.id,
    scenario_name: scenario.name,
    project_id: scenario.project_id,
    environment_id: environmentId,
    status,
    trigger: 'manual',
    started_at: startedAt,
    finished_at: now(),
    duration_ms: 100,
    total_steps: steps.length,
    ok_count: results.filter((r) => r.ok).length,
    fail_count: results.filter((r) => !r.ok).length,
    skipped_count: 0,
    failure_kind: failed ? 'assertion' : null,
    failed_step_index: failed ? results.findIndex((r) => !r.ok) : null,
    failed_step_name: failed ? results.find((r) => !r.ok)?.endpoint_name ?? null : null,
    recovered: false,
    variables,
    results,
    cancelled: false,
    stopped_on_failure: failed,
    vars_snapshots: [],
    warnings: [],
  }
  state.scenarioRuns.unshift(run)
  return run
}

function handleBatchRun(rawArgs: Any): Any {
  const args = rawArgs.args ?? rawArgs
  const suiteId = args.suite_id ?? args.suiteId ?? null
  const suite = suiteId ? state.suites.find((s) => s.id === suiteId) : undefined
  let scenarioIds: string[] = args.scenario_ids ?? args.scenarioIds ?? []
  if (!scenarioIds.length) {
    scenarioIds = suite?.items?.map((i: Any) => i.scenario_id) ?? suite?.scenario_ids ?? []
  }
  const mode = args.mode ?? 'serial'
  const batchId = uid('batch')
  const batch: Any = {
    id: batchId,
    project_id: state.activeProjectId,
    suite_id: suiteId,
    parent_batch_id: args.parent_batch_id ?? null,
    pass_vars: false,
    environment_id: state.activeProjectId ? state.activeEnvironmentIds[state.activeProjectId] ?? null : null,
    status: 'running',
    mode,
    concurrency: args.concurrency ?? 3,
    failure_policy: args.failure_policy ?? 'continue',
    retry_count: args.retry_count ?? 0,
    skip_disabled: args.skip_disabled ?? true,
    total_count: scenarioIds.length,
    passed_count: 0,
    failed_count: 0,
    skipped_count: 0,
    cancelled_count: 0,
    running_count: 0,
    pending_count: scenarioIds.length,
    started_at: now(),
    finished_at: null,
    duration_ms: null,
    created_at: now(),
    items: [] as Any[],
  }
  const items = scenarioIds.map((sid, i) => {
    const sc = state.scenarios.find((s) => s.id === sid)
    const fail = sc?.__failStep !== undefined
    return {
      id: uid('bi'),
      batch_id: batchId,
      scenario_id: sid,
      scenario_name: sc?.name ?? sid,
      status: fail ? 'failed' : 'passed',
      sort_order: i,
      attempt: 1,
      duration_ms: 20 + i,
      error: fail ? 'assertion failed' : null,
    }
  })
  const deferMs = Number(suite?.__delayMs ?? (state as Any).__batchDelayMs ?? 0)
  const finish = () => {
    batch.items = items
    batch.passed_count = items.filter((i) => i.status === 'passed').length
    batch.failed_count = items.filter((i) => i.status === 'failed').length
    batch.pending_count = 0
    batch.status = batch.failed_count > 0 ? 'failed' : 'completed'
    batch.finished_at = now()
    batch.duration_ms = 100
    persist()
    queueMicrotask(() => {
      emitSync('miyo:test-batch-progress', {
        project_id: batch.project_id,
        batch_id: batchId,
        status: batch.status,
        total: batch.total_count,
        done: items.length,
        passed: batch.passed_count,
        failed: batch.failed_count,
        skipped: 0,
        cancelled: 0,
        running: 0,
      })
    })
  }
  if (deferMs > 0) {
    batch.items = items.map((i) => ({ ...i, status: 'pending' }))
    batch.status = 'running'
    state.batches.unshift(batch)
    const timer = setTimeout(() => {
      pendingBatches.delete(batchId)
      if (batch.status === 'running') finish()
    }, deferMs)
    pendingBatches.set(batchId, { timer, complete: finish })
    return batch
  }
  finish()
  state.batches.unshift(batch)
  queueMicrotask(() => {
    emitSync('miyo:test-batch-progress', {
      project_id: batch.project_id,
      batch_id: batchId,
      status: batch.status,
      total: batch.total_count,
      done: items.length,
      passed: batch.passed_count,
      failed: batch.failed_count,
      skipped: 0,
      cancelled: 0,
      running: 0,
    })
  })
  return batch
}

function mockPluginManifest(id: string, opts: { highRisk?: boolean; unsigned?: boolean } = {}) {
  const permissions = opts.highRisk ? ['runtime.process.start', 'std.network'] : ['std.network']
  return {
    id,
    name: 'Kafka 调试工作台',
    description: 'Kafka 调试与消费组观察',
    version: '0.1.3',
    permissions,
    platforms: ['macos-arm64', 'macos-x64', 'linux-x64', 'windows-x64'],
    authors: ['Miyo'],
    entry: 'index.html',
    min_app_version: '0.0.86',
    sdk_version: 1,
    kind: 'ui-sidecar',
    nav: [{ id: 'kafka', label: 'Kafka 调试工作台', route: `/p/com-miyo-kafka` }],
  }
}

function mockPluginView(id: string, opts: { highRisk?: boolean; unsigned?: boolean } = {}) {
  return {
    id,
    kind: 'ui-sidecar',
    version: '0.1.3',
    state: 'installed',
    source: 'local',
    manifest: mockPluginManifest(id, opts),
    integrity: 'sha256-e2e',
    signed: !opts.unsigned,
    granted_permissions: opts.highRisk ? ['runtime.process.start', 'std.network'] : ['std.network'],
    install_path: '/e2e/plugins/kafka',
    error: null,
    installed_at: now(),
    updated_at: now(),
    enabled: false,
    files_verified: true,
    last_verified_at: now(),
  }
}

function handlePluginCommand(cmd: string, args: Any): unknown | undefined {
  if (cmd === 'plugin_list_installed') return clone(state.plugins)
  if (cmd === 'plugin_list_catalog') {
    const java = state.plugins.find((p) => p.id === 'com.miyo.java-debug')
    return [
      {
        manifest: {
          id: 'com.miyo.java-debug',
          name: 'Java 方法调试',
          name_key: 'pnav.javaDebug',
          description: '发现本机 Java 进程、注入调试 Agent、类 / Bean / 方法浏览与受控调用。',
          description_key: 'plugins.javaDebugDesc',
          version: '0.1.0',
          authors: ['Miyo'],
          icon: 'package',
          kind: 'ui',
          min_app_version: '0.0.86',
          sdk_version: 1,
          permissions: [
            'std.storage',
            'std.env.read',
            'std.notify',
            'std.log',
            'std.events',
            'java.process.discover',
            'java.runtime.attach',
            'java.class.inspect',
            'java.method.invoke',
          ],
        },
        source: 'builtin',
        installed: Boolean(java),
        installed_version: java ? java.version : null,
        compatible: true,
      },
    ]
  }
  if (cmd === 'plugin_market_index') {
    return {
      schemaVersion: 1,
      updated_at: now(),
      trust: 'official',
      platform: 'macos-arm64',
      plugins: [
        {
          id: 'com.miyo.java-debug',
          name: 'Java 方法调试',
          authors: ['Miyo'],
          version: '0.1.0',
          description: '发现本机 Java 进程、注入调试 Agent、类 / Bean / 方法浏览与受控调用。',
          category: 'debuggers',
          permissions: [
            'std.storage',
            'std.env.read',
            'std.notify',
            'std.log',
            'std.events',
            'java.process.discover',
            'java.runtime.attach',
            'java.class.inspect',
            'java.method.invoke',
          ],
          min_app_version: '0.0.86',
          sdk_version: 1,
          changelog: '0.1.0 Java Debug 2.0：Attach 链路（launcher sidecar + 注入式 Agent + Spring 捕获）。',
          download_url: '',
          downloads: null,
        },
        {
          id: 'com.miyo.kafka',
          name: 'Kafka 调试',
          authors: ['Miyo'],
          version: '0.1.3',
          description: 'Kafka 集群、Topic、消息生产与消费调试工作台。',
          category: 'messaging',
          permissions: ['std.storage', 'std.events', 'runtime.process.start', 'runtime.process.stop'],
          min_app_version: '0.0.86',
          sdk_version: 1,
          changelog: '0.1.3 统一下拉组件；修复 Topic 消费者查询与 Group 保留逻辑。',
          download_url: '',
          icon: 'data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCA2NCA2NCI+PHJlY3Qgd2lkdGg9IjY0IiBoZWlnaHQ9IjY0IiByeD0iMTIiIGZpbGw9IiNmZmZmZmYiLz48ZyB0cmFuc2Zvcm09InRyYW5zbGF0ZSgxMiAxMikgc2NhbGUoMS42NjY3KSIgZmlsbD0iIzExMTExMSI+PHBhdGggZD0iTTkuNzEgMi4xMzZhMS40MyAxLjQzIDAgMCAwLTIuMDQ3IDBoLS4wMDdhMS40OCAxLjQ4IDAgMCAwLS40MjEgMS4wNDJjMCAuNDEuMTYxLjc3Ny40MjIgMS4wMzlsLjAwNy4wMDdjLjI1Ny4yNjQuNjE2LjQyNiAxLjAxOS40MjYuNDA0IDAgLjc2Ni0uMTYyIDEuMDI3LS40MjZsLjAwMy0uMDA3Yy4yNjEtLjI2Mi40MjEtLjYyOS40MjEtMS4wMzkgMC0uNDA4LS4xNTktLjc3Ny0uNDIxLTEuMDQySDkuNzF6TTguNjgzIDIyLjI5NWMuNDA0IDAgLjc2Ni0uMTY3IDEuMDI3LS40MjlsLjAwMy0uMDA4Yy4yNjEtLjI2MS40MjEtLjYzMS40MjEtMS4wMzYgMC0uNDEtLjE1OS0uNzc4LS40MjEtMS4wNDRIOS43MWExLjQyIDEuNDIgMCAwIDAtMS4wMjctLjQzMiAxLjQgMS40IDAgMCAwLTEuMDIuNDMyaC0uMDA3Yy0uMjYuMjY2LS40MjIuNjM0LS40MjIgMS4wNDQgMCAuNDA2LjE2MS43NzUuNDIyIDEuMDM2bC4wMDcuMDA4Yy4yNTguMjYyLjYxNy40MjkgMS4wMi40Mjl6bTcuODktNC40NjJjLjM1OS0uMDk2LjY4My0uMzMuODgyLS42ODRsLjAyNy0uMDUyYTEuNDcgMS40NyAwIDAgMCAuMTE0LTEuMDY3IDEuNDU0IDEuNDU0IDAgMCAwLS42NzUtLjg5NmwtLjAyMS0uMDE0YTEuNDI1IDEuNDI1IDAgMCAwLTEuMDc4LS4xMzJjLS4zNi4wOTEtLjY4NC4zMzUtLjg4MS42ODYtLjIuMzQ5LS4yNDEuNzUtLjE0NiAxLjExOS4wOTkuMzYzLjMzLjY5MS42NzUuODk2aC4wMDJjLjM0Ni4yMDMuNzM3LjIzOSAxLjEwMS4xNDR6bS02LjQwNS03LjM0MmEyLjA4MyAyLjA4MyAwIDAgMC0xLjQ4NS0uNjI3Yy0uNTggMC0xLjEwMy4yNDItMS40ODIuNjI3LS4zNzguMzg1LS42MTIuOTE2LS42MTIgMS41MDdzLjIzMyAxLjEyNC42MTIgMS41MTRhMi4wOCAyLjA4IDAgMCAwIDIuOTY3IDBjLjM3OS0uMzkuNjEyLS45MjMuNjEyLTEuNTE0cy0uMjMzLTEuMTIyLS42MTItMS41MDd6bS0uODM1LTIuNTFjLjg0My4xNDEgMS42LjU1MiAyLjE3OCAxLjE0NGguMDA0Yy4wOTIuMDkzLjE4Mi4xOTYuMjY1LjI5OWwxLjQ0Ni0uODUxYTMuMTc2IDMuMTc2IDAgMCAxLS4wNDctMS44MDggMy4xNDkgMy4xNDkgMCAwIDEgMS40NTYtMS45MjZsLjAyNS0uMDE2YTMuMDYyIDMuMDYyIDAgMCAxIDIuMzQ1LS4zMDZjLjc3LjIxIDEuNDY1LjcyMSAxLjg5OCAxLjQ4MnYuMDAyYy40MzEuNzU3LjUxOCAxLjYyNi4zMTMgMi40MDhhMy4xNDUgMy4xNDUgMCAwIDEtMS40NTYgMS45MjhsLS4xOTguMTE4aC0uMDJhMy4wOTUgMy4wOTUgMCAwIDEtMi4xNTQuMjAxIDMuMTI3IDMuMTI3IDAgMCAxLTEuNTE0LS45NDRsLTEuNDQ0Ljg0OGE0LjE2MiA0LjE2MiAwIDAgMSAwIDIuODc5bDEuNDQ0Ljg0NmMuNDEzLS40Ny45MzktLjc4OSAxLjUxNC0uOTQ0YTMuMDQxIDMuMDQxIDAgMCAxIDIuMzcxLjMxOWwuMDQ4LjAyM3YuMDAyYTMuMTcgMy4xNyAwIDAgMSAxLjQwOCAxLjkwNiAzLjIxNSAzLjIxNSAwIDAgMS0uMzEzIDIuNDA1bC0uMDI2LjA1My0uMDAzLS4wMDVhMy4xNDcgMy4xNDcgMCAwIDEtMS44NjcgMS40MzYgMy4wOTYgMy4wOTYgMCAwIDEtMi4zNzEtLjMxOHYtLjAwNmEzLjE1NiAzLjE1NiAwIDAgMS0xLjQ1Ni0xLjkyNyAzLjE3NSAzLjE3NSAwIDAgMSAuMDQ3LTEuODA1bC0xLjQ0Ni0uODQ4YTMuOTA1IDMuOTA1IDAgMCAxLS4yNjUuMjk0bC0uMDA0LjAwNWEzLjkzOCAzLjkzOCAwIDAgMS0yLjE3OCAxLjEzOHYxLjY5OWEzLjA5IDMuMDkgMCAwIDEgMS41Ni44NjJsLjAwMi4wMDRjLjU2NS41NzIuOTE0IDEuMzY4LjkxNCAyLjI0MyAwIC44NzMtLjM1IDEuNjY0LS45MTQgMi4yMzlsLS4wMDIuMDA5YTMuMSAzLjEgMCAwIDEtMi4yMS45MzEgMy4xIDMuMSAwIDAgMS0yLjIwNi0uOTNoLS4wMDJ2LS4wMDlhMy4xODYgMy4xODYgMCAwIDEtLjkxNi0yLjIzOWMwLS44NzUuMzUtMS42NzIuOTE2LTIuMjQzdi0uMDA0aC4wMDJhMy4xIDMuMSAwIDAgMSAxLjU1OC0uODYydi0xLjY5OWEzLjkyNiAzLjkyNiAwIDAgMS0yLjE3Ni0xLjEzOGwtLjAwNi0uMDA1YTQuMDk4IDQuMDk4IDAgMCAxLTEuMTczLTIuODc0YzAtMS4xMjIuNDUyLTIuMTM2IDEuMTczLTIuODcyaC4wMDZhMy45NDcgMy45NDcgMCAwIDEgMi4xNzYtMS4xNDRWNi4yODlhMy4xMzcgMy4xMzcgMCAwIDEtMS41NTgtLjg2NGgtLjAwMnYtLjAwNGEzLjE5MiAzLjE5MiAwIDAgMS0uOTE2LTIuMjQzYzAtLjg3MS4zNS0xLjY2OS45MTYtMi4yNDNsLjAwMi0uMDAyQTMuMDg0IDMuMDg0IDAgMCAxIDguNjgzIDBjLjg2MSAwIDEuNjQxLjM1NSAyLjIxLjkzMnYuMDAyaC4wMDJjLjU2NS41NzQuOTE0IDEuMzcyLjkxNCAyLjI0MyAwIC44NzYtLjM1IDEuNjY3LS45MTQgMi4yNDNsLS4wMDIuMDA1YTMuMTQyIDMuMTQyIDAgMCAxLTEuNTYuODY0djEuNjkyem04LjEyMS0xLjEyOWwtLjAxMi0uMDE5YTEuNDUyIDEuNDUyIDAgMCAwLS44Ny0uNjY4IDEuNDMgMS40MyAwIDAgMC0xLjEwMy4xNDZoLjAwMmMtLjM0Ny4yLS41OC41MjktLjY3Ny44OTYtLjA5NS4zNjUtLjA1NC43NjguMTQ2IDEuMTE5bC4wMDcuMDA5Yy4yLjM0Ny41MTkuNTc5Ljg3NC42NzMuMzU3LjEwMy43NTUuMDU5IDEuMDk4LS4xNDRsLjAxOS0uMDA5YTEuNDcgMS40NyAwIDAgMCAuNjU3LS44ODUgMS40OTMgMS40OTMgMCAwIDAtLjE0MS0xLjExOCIvPjwvZz48L3N2Zz4=',
          downloads: {
            'linux-x64': 'https://example.test/com.miyo.kafka-0.1.3-linux-x64.miyo',
            'macos-arm64': 'https://example.test/com.miyo.kafka-0.1.3-macos-arm64.miyo',
            'macos-x64': 'https://example.test/com.miyo.kafka-0.1.3-macos-x64.miyo',
            'windows-x64': 'https://example.test/com.miyo.kafka-0.1.3-windows-x64.miyo',
          },
        },
        {
          id: 'com.miyo.xxl-job',
          name: 'XXL-JOB 管理工作台',
          authors: ['Miyo'],
          version: '0.0.1',
          description: 'XXL-JOB 调度管理工作台：多 Admin 实例管理、任务管理与手动触发、GLUE 源码与历史版本、Cron 调试、执行器管理、调度 / 执行日志。',
          category: 'scheduling',
          permissions: ['std.storage', 'std.events', 'runtime.process.start', 'runtime.process.stop'],
          min_app_version: '0.0.86',
          sdk_version: 1,
          changelog: '0.0.1 首个独立发布：Admin 实例管理、调度总览、任务管理、GLUE 开发工作台、Cron 调试、执行器管理与调度日志工作台。',
          download_url: '',
          icon: 'data:image/webp;base64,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',
          downloads: {
            'linux-x64': 'https://example.test/com.miyo.xxl-job-0.0.1-linux-x64.miyo',
            'macos-arm64': 'https://example.test/com.miyo.xxl-job-0.0.1-macos-arm64.miyo',
            'macos-x64': 'https://example.test/com.miyo.xxl-job-0.0.1-macos-x64.miyo',
            'windows-x64': 'https://example.test/com.miyo.xxl-job-0.0.1-windows-x64.miyo',
          },
        },
      ],
    }
  }
  if (cmd === 'plugin_inspect_package' || cmd === 'plugin_inspect_from_url') {
    const src = String(args.path ?? args.url ?? '')
    const unsigned = src.includes('unsigned')
    const highRisk = src.includes('high') || (src.includes('kafka') && !unsigned)
    return {
      manifest: mockPluginManifest('com.miyo.kafka', { highRisk, unsigned }),
      integrity: 'sha256-e2e',
      signed: !unsigned,
      origin: cmd === 'plugin_inspect_from_url' ? 'remote' : 'package',
      path: src,
    }
  }
  if (cmd === 'plugin_install_from_path' || cmd === 'plugin_install_from_cached' || cmd === 'plugin_update_from_path') {
    const src = String(args.path ?? args.url ?? '')
    const unsigned = src.includes('unsigned')
    const highRisk = src.includes('high') || (src.includes('kafka') && !unsigned)
    const id = src.includes('fail') ? 'com.miyo.kafka-fail' : 'com.miyo.kafka'
    let plugin = state.plugins.find((p) => p.id === id)
    if (!plugin || cmd === 'plugin_install_from_path') {
      plugin = mockPluginView(id, { highRisk, unsigned })
      const idx = state.plugins.findIndex((p) => p.id === id)
      if (idx >= 0) state.plugins[idx] = plugin
      else state.plugins.push(plugin)
    }
    persist()
    return clone(plugin)
  }
  if (cmd === 'plugin_set_enabled') {
    const plugin = state.plugins.find((p) => p.id === args.id)
    if (plugin) {
      plugin.enabled = !!args.enabled
      plugin.state = plugin.enabled ? 'enabled' : 'installed'
      plugin.updated_at = now()
    }
    persist()
    return clone(plugin)
  }
  if (cmd === 'plugin_uninstall') {
    state.plugins = state.plugins.filter((p) => p.id !== args.id)
    persist()
    return null
  }
  if (cmd === 'plugin_sidecar_start') {
    if (args.id === 'com.miyo.kafka-fail') {
      throw { code: 'SIDECAR_START_FAILED', message: 'Sidecar 启动失败：端口被占用' }
    }
    return { ok: true, status: 'running' }
  }
  if (cmd === 'plugin_sidecar_stop') return null
  if (cmd === 'plugin_sidecar_status') return []
  if (cmd === 'plugin_versions') return []
  if (cmd === 'plugin_logs') return []
  if (cmd === 'plugin_verify_integrity') return true
  if (cmd === 'plugin_set_permissions') return null
  if (cmd === 'plugin_data_get') return null
  if (cmd === 'plugin_data_set') return null
  if (cmd === 'plugin_session_create') return 'e2e-session-token'
  if (cmd === 'plugin_report_error') {
    const plugin = state.plugins.find((p) => p.id === args.id)
    if (plugin) {
      plugin.enabled = false
      plugin.state = 'error'
      plugin.error = String(args.message ?? '')
      plugin.updated_at = now()
      persist()
    }
    return null
  }
  if (cmd === 'plugin_rollback') return { version: '0.1.3' }
  return undefined
}

export async function invokeMock<T>(cmd: string, args: Any = {}): Promise<T> {
  const bare = cmd.startsWith('plugin:miyo|') ? cmd.slice('plugin:miyo|'.length) : cmd
  state.calls.push(bare)

  const pluginResult = handlePluginCommand(bare, args)
  if (pluginResult !== undefined) return pluginResult as T

  switch (bare) {
    // ---- 项目 / 团队 / 统计 ----
    case 'get_projects':
      return listResponse(state.projects) as T
    case 'save_project': {
      const p = args.project as Any
      const i = state.projects.findIndex((x) => x.id === p.id)
      if (i >= 0) state.projects[i] = { ...p, updated_at: now() }
      else state.projects.push({ ...p, created_at: p.created_at ?? now(), updated_at: now() })
      persist()
      return clone(i >= 0 ? state.projects[i] : state.projects[state.projects.length - 1]) as T
    }
    case 'delete_project':
      state.projects = state.projects.filter((p) => p.id !== args.projectId)
      state.endpoints = state.endpoints.filter((e) => e.project_id !== args.projectId)
      state.environments = state.environments.filter((e) => e.project_id !== args.projectId)
      if (state.activeProjectId === args.projectId) state.activeProjectId = null
      persist()
      return undefined as T
    case 'set_active_project': {
      state.activeProjectId = args.projectId ?? null
      persist()
      return clone(state.projects.find((p) => p.id === args.projectId) ?? null) as T
    }
    case 'get_active_project':
      return clone(state.projects.find((p) => p.id === state.activeProjectId) ?? null) as T
    case 'update_projects_order':
      return undefined as T
    case 'list_project_stats':
      return state.projects.map((p) => {
        const eps = state.endpoints.filter((e) => e.project_id === p.id)
        const histories = state.histories.filter((h) => h.project_id === p.id)
        const latest = [...eps].sort((a, b) => String(b.updated_at).localeCompare(String(a.updated_at)))[0]
        const failed = histories.filter((h) => {
          const st = Number(h.status)
          return (st >= 400) || (h.status == null && h.error)
        }).length
        return {
          project_id: p.id,
          endpoint_count: eps.length,
          scenario_count: state.scenarios.filter((s) => s.project_id === p.id).length,
          request_count: histories.length,
          ok_count: histories.length - failed,
          fail_count: failed,
          latest_method: latest?.method ?? null,
          latest_path: latest?.path ?? null,
          updated_at: p.updated_at,
        }
      }) as T
    case 'list_project_quality':
      return state.projects.map((p) => ({ project_id: p.id, total_runs: 0, passed_runs: 0, failed_runs: 0 })) as T
    case 'list_recent_activities':
      return recentActivities(args.limit ?? 6) as T
    case 'list_teams':
      return listResponse(state.teams) as T
    case 'create_team': {
      const team = { id: uid('team'), name: args.name, created_at: now(), updated_at: now() }
      state.teams.push(team)
      persist()
      return clone(team) as T
    }
    case 'delete_team':
      state.teams = state.teams.filter((t) => t.id !== args.id)
      persist()
      return undefined as T

    // ---- 接口 / 文件夹 ----
    case 'list_endpoints':
      return listResponse(state.endpoints.filter((e) => e.project_id === (args.projectId ?? state.activeProjectId))) as T
    case 'list_endpoint_summaries':
      return listResponse(
        state.endpoints
          .filter((e) => e.project_id === (args.projectId ?? state.activeProjectId))
          .map((e) => ({
            id: e.id,
            project_id: e.project_id,
            folder_id: e.folder_id,
            name: e.name,
            method: e.method,
            path: e.path,
            description: e.description,
            status: e.status,
            sort_order: e.sort_order,
          })),
      ) as T
    case 'get_endpoint':
      return clone(state.endpoints.find((e) => e.id === args.endpointId) ?? null) as T
    case 'save_endpoint': {
      const ep = args.endpoint as Any
      const i = state.endpoints.findIndex((x) => x.id === ep.id)
      if (i >= 0) state.endpoints[i] = { ...ep, updated_at: now() }
      else state.endpoints.push({ ...ep, created_at: ep.created_at ?? now(), updated_at: now() })
      persist()
      return clone(state.endpoints.find((x) => x.id === ep.id)) as T
    }
    case 'delete_endpoint':
      state.endpoints = state.endpoints.filter((e) => e.id !== args.endpointId)
      persist()
      return undefined as T
    case 'duplicate_endpoint': {
      const src = state.endpoints.find((e) => e.id === args.endpointId)
      if (!src) throw { code: 'NOT_FOUND', message: 'endpoint not found' }
      const copy = { ...clone(src), id: uid('ep'), name: `${src.name} 副本`, created_at: now(), updated_at: now() }
      state.endpoints.push(copy)
      persist()
      return clone(copy) as T
    }
    case 'list_folders':
      return listResponse(state.folders.filter((f) => f.project_id === args.projectId)) as T
    case 'save_folder': {
      const f = args.folder as Any
      const i = state.folders.findIndex((x) => x.id === f.id)
      if (i >= 0) state.folders[i] = { ...f, updated_at: now() }
      else state.folders.push({ ...f, created_at: now(), updated_at: now() })
      persist()
      return clone(state.folders.find((x) => x.id === f.id)) as T
    }
    case 'delete_folder':
      state.folders = state.folders.filter((f) => f.id !== args.folderId)
      persist()
      return undefined as T

    // ---- 环境 ----
    case 'list_environments':
      return listResponse(state.environments.filter((e) => e.project_id === args.projectId)) as T
    case 'save_environment': {
      const env = args.environment as Any
      const i = state.environments.findIndex((x) => x.id === env.id)
      if (i >= 0) state.environments[i] = { ...env, updated_at: now() }
      else state.environments.push({ ...env, created_at: now(), updated_at: now() })
      state.activeEnvironmentIds[env.project_id] = env.id
      persist()
      return clone(state.environments.find((x) => x.id === env.id)) as T
    }
    case 'set_active_environment': {
      const env = state.environments.find((e) => e.id === args.environmentId) ?? null
      if (env) state.activeEnvironmentIds[env.project_id] = env.id
      persist()
      return clone(env) as T
    }
    case 'get_active_environment': {
      const id = state.activeProjectId ? state.activeEnvironmentIds[state.activeProjectId] : null
      return clone(state.environments.find((e) => e.id === id) ?? null) as T
    }
    case 'delete_environment':
      state.environments = state.environments.filter((e) => e.id !== args.environmentId)
      persist()
      return undefined as T
    case 'get_global_variables':
      return clone(state.globalVariables) as T
    case 'save_global_variables':
      state.globalVariables = args.variables ?? []
      persist()
      return undefined as T
    case 'get_global_params':
      return clone(state.globalParams) as T
    case 'save_global_params':
      state.globalParams = args.params ?? []
      persist()
      return undefined as T

    // ---- 请求执行与历史 ----
    case 'execute_request': {
      const a = args.args as Any
      const projectId = a.project_id ?? state.activeProjectId
      const h = recordHistory({
        projectId,
        endpointId: a.endpoint_id ?? null,
        method: a.method ?? 'GET',
        url: a.url ?? '',
        status: 200,
        durationMs: 42,
      })
      persist()
      return clone({
        status: 200,
        headers: [['content-type', 'application/json']],
        body: JSON.stringify({ ok: true, url: a.url }),
        content_type: 'application/json',
        duration_ms: 42,
        size_bytes: 26,
        truncated: false,
        request: { url: a.url, method: a.method, headers: [], body: null },
        history_id: h.id,
      }) as T
    }
    case 'cancel_request':
      return false as T
    case 'list_request_histories': {
      let rows = state.histories.filter((h) => h.project_id === (args.projectId ?? state.activeProjectId))
      if (args.endpointId) rows = rows.filter((h) => h.endpoint_id === args.endpointId)
      return clone(rows).slice(0, args.limit ?? 100) as T
    }
    case 'delete_request_history':
      state.histories = state.histories.filter((h) => h.id !== args.id && h.id !== args.historyId)
      persist()
      return undefined as T
    case 'clear_request_histories':
      state.histories = state.histories.filter((h) => h.project_id !== args.projectId)
      persist()
      return 0 as T
    case 'list_recent_activities':
      return recentActivities(args.limit ?? 6) as T
    case 'get_response_body':
      return '' as T
    case 'parse_curl_command':
      return { method: 'GET', url: 'https://example.test', headers: [], body: null } as T

    // ---- 场景 ----
    case 'list_scenarios':
      return listResponse(state.scenarios.filter((s) => s.project_id === (args.projectId ?? state.activeProjectId))) as T
    case 'list_scenario_summaries':
      return state.scenarios.map((s) => ({
        ...clone(s),
        last_run: state.scenarioRuns.find((r) => r.scenario_id === s.id) ?? null,
        run_count: state.scenarioRuns.filter((r) => r.scenario_id === s.id).length,
        ok_run_count: state.scenarioRuns.filter((r) => r.scenario_id === s.id && r.status === 'ok').length,
        fail_run_count: state.scenarioRuns.filter((r) => r.scenario_id === s.id && r.status !== 'ok').length,
      })) as T
    case 'save_scenario': {
      const sc = args.scenario as Any
      const i = state.scenarios.findIndex((x) => x.id === sc.id)
      if (i >= 0) state.scenarios[i] = { ...sc, updated_at: now() }
      else state.scenarios.push({ ...sc, created_at: now(), updated_at: now() })
      persist()
      return clone(state.scenarios.find((x) => x.id === sc.id)) as T
    }
    case 'delete_scenario':
      state.scenarios = state.scenarios.filter((s) => s.id !== args.scenarioId && s.id !== args.id)
      persist()
      return undefined as T
    case 'list_scenario_folders':
      return listResponse(state.scenarioFolders) as T
    case 'save_scenario_folder': {
      const f = args.folder as Any
      const i = state.scenarioFolders.findIndex((x) => x.id === f.id)
      if (i >= 0) state.scenarioFolders[i] = f
      else state.scenarioFolders.push({ ...f, id: f.id ?? uid('sf'), created_at: now() })
      persist()
      return clone(f) as T
    }
    case 'delete_scenario_folder':
      state.scenarioFolders = state.scenarioFolders.filter((f) => f.id !== args.folderId)
      persist()
      return undefined as T
    case 'run_scenario': {
      const scenarioId = args.scenario_id ?? args.scenarioId ?? args.id
      const sc = state.scenarios.find((s) => s.id === scenarioId) ?? state.scenarios[0]
      if (!sc) throw { code: 'NOT_FOUND', message: 'scenario not found' }
      const delayMs = Number(sc.__runDelayMs ?? 0)
      if (delayMs > 0) {
        const runId = args.run_id ?? uid('run')
        const envId = args.environmentId ?? args.environment_id ?? null
        const run: Any = {
          id: runId,
          scenario_id: sc.id,
          scenario_name: sc.name,
          project_id: sc.project_id,
          environment_id: envId,
          status: 'running',
          trigger: 'manual',
          started_at: now(),
          finished_at: null,
          duration_ms: null,
          total_steps: (sc.steps ?? []).length,
          ok_count: 0,
          fail_count: 0,
          skipped_count: 0,
          failure_kind: null,
          failed_step_index: null,
          failed_step_name: null,
          recovered: false,
          variables: {},
          results: [],
          cancelled: false,
          stopped_on_failure: false,
          vars_snapshots: [],
          warnings: [],
        }
        state.scenarioRuns.unshift(run)
        persist()
        return await new Promise<T>((resolve) => {
          const timer = setTimeout(() => {
            pendingScenarioRuns.delete(runId)
            const idx = state.scenarioRuns.indexOf(run)
            if (idx >= 0) state.scenarioRuns.splice(idx, 1)
            const done = runScenarioExecution(sc, envId)
            done.id = runId
            state.scenarioRuns.unshift(done)
            persist()
            resolve(clone(done) as T)
          }, delayMs)
          pendingScenarioRuns.set(runId, { run, timer, resolve })
        })
      }
      const run = runScenarioExecution(sc, args.environmentId ?? args.environment_id ?? null)
      if (args.run_id) run.id = args.run_id
      persist()
      return clone(run) as T
    }
    case 'list_scenario_runs':
      return clone(
        state.scenarioRuns
          .filter((r) => !args.scenarioId || r.scenario_id === args.scenarioId)
          .map((r) => ({
            id: r.id,
            scenario_id: r.scenario_id,
            scenario_name: r.scenario_name,
            project_id: r.project_id,
            status: r.status,
            trigger: r.trigger,
            started_at: r.started_at,
            finished_at: r.finished_at,
            duration_ms: r.duration_ms,
            total_steps: r.total_steps,
            ok_count: r.ok_count,
            fail_count: r.fail_count,
            skipped_count: 0,
            failure_kind: r.failure_kind,
            failed_step_index: r.failed_step_index,
            failed_step_name: r.failed_step_name,
            recovered: false,
          })),
      ) as T
    case 'get_scenario_run': {
      const run = state.scenarioRuns.find((r) => r.id === args.runId)
      return clone(run ?? null) as T
    }
    case 'list_run_history': {
      const rows = state.scenarioRuns.map((r) => ({
        id: r.id,
        scenario_id: r.scenario_id,
        scenario_name: r.scenario_name,
        project_id: r.project_id,
        folder_id: null,
        environment_id: r.environment_id ?? null,
        trigger: r.trigger,
        batch_id: r.batch_id ?? null,
        status: r.status,
        started_at: r.started_at,
        finished_at: r.finished_at,
        duration_ms: r.duration_ms,
        total_steps: r.total_steps,
        ok_count: r.ok_count,
        fail_count: r.fail_count,
        skipped_count: 0,
        failure_kind: r.failure_kind,
        failed_step_index: r.failed_step_index,
        failed_step_name: r.failed_step_name,
        recovered: false,
      }))
      return {
        rows: clone(rows),
        total: rows.length,
        ok_count: rows.filter((r) => r.status === 'ok').length,
        fail_count: rows.filter((r) => r.status === 'failed').length,
        cancelled_count: rows.filter((r) => r.status === 'cancelled').length,
        page: 1,
        page_size: 50,
      } as T
    }
    case 'run_history_trend':
      return [] as T
    case 'project_scenario_run_stats':
      return { total: state.scenarioRuns.length, ok: 0, failed: 0 } as T
    case 'list_recent_scenario_runs':
      return clone(state.scenarioRuns).slice(0, args.limit ?? 20) as T
    case 'cancel_scenario_run': {
      const runId = args.runId ?? args.run_id
      const pending = pendingScenarioRuns.get(runId) ?? [...pendingScenarioRuns.values()].find((p) => p.run.status === 'running')
      if (pending) {
        clearTimeout(pending.timer)
        pendingScenarioRuns.delete(pending.run.id)
        pending.run.status = 'cancelled'
        pending.run.cancelled = true
        pending.run.finished_at = now()
        pending.run.duration_ms = 1
        pending.run.failure_kind = 'cancelled'
        persist()
        pending.resolve(clone(pending.run) as T)
      } else {
        const running = state.scenarioRuns.find((r) => (r.id === runId || !runId) && r.status === 'running')
        if (running) {
          running.status = 'cancelled'
          running.cancelled = true
          running.finished_at = now()
          running.duration_ms = 1
          running.failure_kind = 'cancelled'
          persist()
        }
      }
      return true as T
    }
    case 'delete_scenario_run':
      state.scenarioRuns = state.scenarioRuns.filter((r) => r.id !== args.runId)
      persist()
      return undefined as T
    case 'clear_scenario_runs':
      state.scenarioRuns = []
      persist()
      return undefined as T

    // ---- 测试套件 / 批次 ----
    case 'list_test_suites':
      return clone(
        state.suites.map((s) => ({
          ...s,
          items: state.scenarios
            .filter((sc) => (s.scenario_ids ?? []).includes(sc.id))
            .map((sc, i) => ({
              id: `${s.id}_item_${i}`,
              suite_id: s.id,
              scenario_id: sc.id,
              sort_order: i,
              enabled: true,
            })),
        })),
      ) as T
    case 'save_test_suite': {
      const suite = args.suite as Any
      const items = (args.items ?? []) as Any[]
      const i = state.suites.findIndex((x) => x.id === suite.id)
      const saved = {
        ...suite,
        id: suite.id ?? uid('suite'),
        scenario_ids: items.map((it) => it.scenario_id),
        created_at: suite.created_at ?? now(),
        updated_at: now(),
      }
      if (i >= 0) state.suites[i] = saved
      else state.suites.push(saved)
      persist()
      return clone({
        ...saved,
        items: items.map((it, idx) => ({ ...it, id: it.id ?? `${saved.id}_item_${idx}`, suite_id: saved.id, sort_order: idx })),
      }) as T
    }
    case 'delete_test_suite':
      state.suites = state.suites.filter((s) => s.id !== args.suiteId)
      persist()
      return undefined as T
    case 'duplicate_test_suite': {
      const src = state.suites.find((s) => s.id === args.suiteId)
      if (!src) throw { code: 'NOT_FOUND', message: 'suite not found' }
      const copy = { ...src, id: uid('suite'), name: `${src.name} 副本` }
      state.suites.push(copy)
      persist()
      return clone(copy) as T
    }
    case 'run_test_batch':
      return clone(handleBatchRun(args)) as T
    case 'list_test_batches':
      return clone(
        state.batches.map((b) => {
          const { items: _items, ...summary } = b
          return summary
        }),
      ) as T
    case 'get_test_batch':
      return clone(state.batches.find((b) => b.id === (args.id ?? args.batchId)) ?? null) as T
    case 'cancel_test_batch':
    case 'pause_test_batch':
    case 'resume_test_batch': {
      const batchId = args.id ?? args.batchId
      const b = state.batches.find((x) => x.id === batchId)
      const pending = pendingBatches.get(batchId)
      if (b && bare === 'cancel_test_batch') {
        if (pending) clearTimeout(pending.timer)
        pendingBatches.delete(batchId)
        b.status = 'cancelled'
        b.finished_at = now()
        b.cancelled_count = (b.items ?? []).filter((i: Any) => i.status === 'pending').length
        b.items = (b.items ?? []).map((i: Any) => (i.status === 'pending' ? { ...i, status: 'cancelled' } : i))
      } else if (b && bare === 'pause_test_batch') {
        if (pending) clearTimeout(pending.timer)
        b.status = 'paused'
      } else if (b && bare === 'resume_test_batch') {
        if (pending) {
          pending.timer = setTimeout(() => {
            pendingBatches.delete(batchId)
            if (b.status === 'running') pending.complete()
          }, 400)
          b.status = 'running'
        } else {
          b.status = 'completed'
        }
      }
      if (b) {
        b.updated_at = now()
        persist()
        if (bare === 'pause_test_batch' || bare === 'resume_test_batch') {
          queueMicrotask(() => {
            emitSync('miyo:test-batch-progress', {
              project_id: b.project_id,
              batch_id: b.id,
              status: b.status,
              total: b.total_count,
              done: (b.items ?? []).length,
              passed: b.passed_count ?? 0,
              failed: b.failed_count ?? 0,
              skipped: 0,
              cancelled: 0,
              running: b.status === 'running' ? 1 : 0,
            })
          })
        }
      }
      persist()
      return clone(b) as T
    }
    case 'delete_test_batch':
      state.batches = state.batches.filter((b) => b.id !== (args.id ?? args.batchId))
      persist()
      return undefined as T
    case 'recover_test_batches': {
      const recovered = state.batches
        .filter((b) => b.status === 'running')
        .map((b) => {
          b.status = 'interrupted'
          b.updated_at = now()
          return b
        })
      persist()
      return clone(recovered) as T
    }

    // ---- 测试用例 ----
    case 'list_test_cases':
      return clone(state.testCases.filter((c) => !args.endpointId || c.endpoint_id === args.endpointId)) as T
    case 'save_test_case': {
      const tc = args.testCase as Any
      const i = state.testCases.findIndex((x) => x.id === tc.id)
      if (i >= 0) state.testCases[i] = tc
      else state.testCases.push({ ...tc, id: tc.id ?? uid('tc'), created_at: now() })
      persist()
      return clone(state.testCases.find((x) => x.id === tc.id)) as T
    }
    case 'test_endpoint':
    case 'run_test_case': {
      const argsObj = (args.args ?? args) as Any
      const outcome = {
        endpoint_id: argsObj.endpoint?.id ?? argsObj.endpointId ?? null,
        endpoint_name: argsObj.endpoint?.name ?? 'case',
        method: argsObj.endpoint?.method ?? 'GET',
        path: argsObj.endpoint?.path ?? '/',
        ok: true,
        status: 200,
        duration_ms: 15,
        request_error: null,
        outcomes: [{ name: '状态码 200', ok: true, message: null }],
      }
      return clone({ ...outcome, results: [outcome], cancelled: false }) as T
    }
    case 'list_test_case_runs':
      return clone(state.testCaseRuns) as T
    case 'delete_test_case':
      state.testCases = state.testCases.filter((c) => c.id !== args.testCaseId)
      persist()
      return undefined as T

    // ---- Mock ----
    case 'mock_start':
      state.mockRunning = true
      persist()
      return `http://127.0.0.1:${state.mockPort}` as T
    case 'mock_stop':
      state.mockRunning = false
      persist()
      return undefined as T
    case 'mock_stop_all':
      state.mockRunning = false
      return undefined as T
    case 'get_mock_bind':
      return { host: '127.0.0.1', port: state.mockPort } as T
    case 'set_mock_bind':
      state.mockPort = args.port ?? 4010
      return { host: '127.0.0.1', port: state.mockPort } as T
    case 'mock_request_logs':
    case 'list_mock_rules':
      return [] as T
    case 'save_mock_rule':
      return args.rule as T
    case 'delete_mock_rule':
      return undefined as T
    case 'mock_reload':
      return undefined as T
    case 'mock_clear_logs':
      return undefined as T

    // ---- 设置 ----
    case 'get_http_proxy':
      return null as T
    case 'set_http_proxy':
    case 'set_http_timeout_ms':
    case 'set_tls_settings':
    case 'set_mcp_enabled':
    case 'set_mcp_port':
      return undefined as T
    case 'get_http_timeout_ms':
      return 300000 as T
    case 'get_tls_settings':
      return { verify: true, ca_cert_path: null, client_cert_path: null, client_key_path: null } as T
    case 'get_data_dir':
    case 'get_default_data_dir':
      return '/e2e/data' as T
    case 'get_mcp_tools':
    case 'get_mcp_permissions':
    case 'get_sensitive_patterns':
    case 'list_seq_counters':
    case 'cookie_list':
    case 'list_java_projects':
    case 'java_discover_local':
    case 'grpc_list_proto_files':
    case 'grpc_list_services':
      return [] as T
    case 'get_mcp_enabled':
      return true as T
    case 'get_mcp_port':
      return 4110 as T
    case 'get_agent_integration_status':
      return { installed: false, clients: [] } as T
    case 'agent_status':
      return { running: true, port: 4110, tokenPath: '/e2e/data/agent-token' } as T
    case 'ai_get_settings':
      return clone(state.aiSettings) as T
    case 'set_ai_settings':
      state.aiSettings = args.args ?? args.settings ?? state.aiSettings
      persist()
      return undefined as T
    case 'ai_test_connection':
      return undefined as T
    case 'list_operation':
    case 'get_operation':
      return null as T

    // ---- AI 会话 ----
    case 'ai_list_sessions': {
      const pid = args.projectId
      return clone(
        state.aiSessions
          .filter((s) => s.project_id === pid)
          .map((s) => ({ id: s.id, project_id: s.project_id, title: s.title, created_at: s.created_at, updated_at: s.updated_at })),
      ) as T
    }
    case 'ai_get_session': {
      const s = state.aiSessions.find((x) => x.id === args.sessionId)
      return clone(s?.messages ?? []) as T
    }
    case 'ai_get_session_page': {
      const s = state.aiSessions.find((x) => x.id === args.sessionId)
      const all = (s?.messages ?? []) as Any[]
      const limit = Number(args.limit ?? 50)
      const page = all.slice(-limit)
      return clone({
        messages: page,
        hasMore: all.length > page.length,
        nextCursor: page.length ? page[page.length - 1].seq ?? null : null,
        previousCursor: page.length ? page[0].seq ?? null : null,
      }) as T
    }
    case 'ai_delete_session':
      state.aiSessions = state.aiSessions.filter((s) => s.id !== args.sessionId)
      persist()
      return undefined as T
    case 'ai_chat_send': {
      const { sessionId, message, projectId } = args as Any
      let session = state.aiSessions.find((s) => s.id === sessionId)
      if (!session) {
        session = {
          id: sessionId,
          project_id: projectId ?? state.activeProjectId,
          title: String(message ?? '新会话').slice(0, 24),
          created_at: now(),
          updated_at: now(),
          messages: [],
        }
        state.aiSessions.push(session)
      }
      session.messages.push({ id: uid('msg'), role: 'user', content: message, created_at: now() })
      const assistantId = uid('msg')
      session.messages.push({
        id: assistantId,
        role: 'assistant',
        content: `收到：${message}`,
        created_at: now(),
      })
      persist()
      const sid = session.id
      const pid = session.project_id
      queueMicrotask(() => {
        const text = String(message ?? '')
        if (text.includes('审批')) {
          emitSync('miyo:ai-chat', {
            sessionId: sid,
            projectId: pid,
            type: 'tool_start',
            callId: 'call-1',
            name: 'create_scenario',
            args: { name: '订单支付链路' },
          })
          emitSync('miyo:ai-chat', {
            sessionId: sid,
            projectId: pid,
            type: 'tool_result',
            callId: 'call-1',
            ok: true,
            result: { ok: true },
            durationMs: 12,
          })
          emitSync('miyo:ai-chat', {
            sessionId: sid,
            projectId: pid,
            type: 'pending',
            callId: 'call-1',
            name: 'create_scenario',
            risk: 'write',
            args: { name: '订单支付链路' },
          })
          return
        }
        const emitArtifact = (artifactType: string, data: Any) => {
          const session = state.aiSessions.find((s) => s.id === sid)
          if (session) {
            session.messages.push({
              id: uid('msg'),
              role: 'artifact',
              content: '',
              artifact: { type: artifactType, data },
              created_at: now(),
            })
            session.updated_at = now()
            persist()
          }
          emitSync('miyo:ai-chat', { sessionId: sid, projectId: pid, type: 'delta', delta: `已生成${artifactType}` })
          emitSync('miyo:ai-chat', { sessionId: sid, projectId: pid, type: 'artifact', artifactType, data })
          emitSync('miyo:ai-chat', { sessionId: sid, projectId: pid, type: 'done' })
        }
        if (text.includes('分析场景运行') || text.includes('失败分析')) {
          emitArtifact('failure_analysis', {
            ok: false,
            total_steps: 1,
            failed: 1,
            root_cause_summary: '断言失败：响应状态与预期不符',
            rerun_advice: { should_rerun: true, reason: '修复草稿已生成' },
            failed_steps: [
              {
                index: 0,
                name: '下单',
                method: 'POST',
                error_type: 'assertion',
                error: 'expected 200, got 500',
                status: 500,
                possible_causes: ['服务端异常', '请求参数缺失'],
                suggestions: ['检查订单接口入参', '确认测试环境可用'],
                assertion_failures: [],
                root_cause: true,
              },
            ],
            disclaimer: 'E2E mock analysis',
          })
          return
        }
        if (text.includes('修复建议') || text.includes('修复')) {
          const sc = state.scenarios[0]
          const steps = (sc?.steps ?? []).map((st: Any) => ({ ...st, enabled: true }))
          if (steps.length > 0) {
            steps[0] = { ...steps[0], extract: [{ name: 'orderNo', from: 'body', path: '$.orderNo' }] }
          }
          emitArtifact('fix_proposal', {
            run_id: 'run-e2e',
            scenario_id: sc?.id ?? 'sc-ai',
            analysis: {
              ok: false,
              total_steps: steps.length || 1,
              failed: 1,
              root_cause_summary: '断言失败：响应状态与预期不符',
              rerun_advice: { should_rerun: true, reason: '修复草稿已生成' },
              failed_steps: [
                {
                  index: 0,
                  name: '下单',
                  method: 'POST',
                  error_type: 'assertion',
                  error: 'expected 200, got 500',
                  status: 500,
                  possible_causes: ['服务端异常'],
                  suggestions: ['补充 extract 以传递链路变量'],
                  assertion_failures: [],
                  root_cause: true,
                },
              ],
              disclaimer: 'E2E mock analysis',
            },
            changes: [
              {
                step_index: 0,
                step_name: '下单',
                kind: 'extract',
                field: 'extract',
                before: '[]',
                after: 'orderNo ← $.orderNo',
                reason: '下一步依赖订单号',
              },
            ],
            draft_steps: steps,
          })
          return
        }
        if (text.includes('场景草稿') || text.includes('生成场景')) {
          const eps = state.endpoints.filter((ep) => ep.project_id === pid)
          const scenarioId = `sc-ai-${uid('x')}`
          emitArtifact('scenario_draft', {
            scenario: {
              id: scenarioId,
              project_id: pid,
              name: 'AI 生成下单支付链路',
              description: '由 AI 测试工作区生成的场景草稿',
              category: '',
              folder_id: null,
              sort_order: state.scenarios.length,
              __failStep: 0,
              steps: (eps.length ? eps : [{ id: 'ep-missing' }]).slice(0, 2).map((ep: Any, i: number) => ({
                endpoint_id: ep.id,
                name: ep.name ?? `步骤 ${i + 1}`,
                enabled: true,
                extract: i === 0 ? [{ name: 'orderId', from: 'body', path: '$.id' }] : [],
                assertions: [{ type: 'status', op: 'eq', expected: 200 }],
              })),
              created_at: now(),
              updated_at: now(),
            },
            adjustments: [],
            warnings: [],
            var_dependencies: [],
            write_operations: [],
          })
          return
        }
        for (const chunk of ['正在分析：', text]) {
          emitSync('miyo:ai-chat', { sessionId: sid, projectId: pid, type: 'delta', delta: chunk })
        }
        emitSync('miyo:ai-chat', { sessionId: sid, projectId: pid, type: 'done' })
      })
      return undefined as T
    }
    case 'ai_chat_approve': {
      const session = state.aiSessions.find((s) => s.id === args.sessionId)
      if (session) {
        queueMicrotask(() =>
          emitSync('miyo:ai-chat', {
            sessionId: session.id,
            projectId: session.project_id,
            type: 'done',
          }),
        )
      }
      return undefined as T
    }
    case 'ai_chat_cancel': {
      const session = state.aiSessions.find((s) => s.id === args.sessionId)
      if (session) {
        queueMicrotask(() =>
          emitSync('miyo:ai-chat', {
            sessionId: session.id,
            projectId: session.project_id,
            type: 'cancelled',
          }),
        )
      }
      return undefined as T
    }
    case 'ai_analyze_dependencies':
      return { nodes: [], edges: [] } as T
    case 'ai_analyze_coverage':
      return { total: 0, covered: 0, items: [] } as T
    case 'ai_generate_test_case_drafts':
    case 'ai_propose_fix':
      return [] as T
    case 'ai_save_scenario_draft': {
      const draft = {
        id: uid('draft'),
        scenario_id: args.scenarioId ?? args.scenario_id ?? null,
        base: clone(args.base),
        draft: clone(args.draft),
        summary: args.summary ?? '',
        source: args.source ?? 'chat',
        created_at: now(),
        applied_at: null,
      }
      state.aiDrafts.unshift(draft)
      persist()
      return draft.id as T
    }
    case 'ai_list_scenario_drafts': {
      const sid = args.scenarioId ?? args.scenario_id
      const limit = Number(args.limit ?? 20)
      return clone(state.aiDrafts.filter((d) => !sid || d.scenario_id === sid).slice(0, limit)) as T
    }
    case 'ai_apply_scenario_draft': {
      const id = args.draftId ?? args.draft_id
      const draft = state.aiDrafts.find((d) => d.id === id)
      if (draft) {
        const idx = state.scenarios.findIndex((s) => s.id === draft.scenario_id)
        if (idx >= 0) state.scenarios[idx] = { ...state.scenarios[idx], ...draft.draft, steps: clone(draft.draft.steps) }
        draft.applied_at = now()
        persist()
      }
      return undefined as T
    }
    case 'ai_revert_scenario_draft': {
      const id = args.draftId ?? args.draft_id
      const draft = state.aiDrafts.find((d) => d.id === id)
      if (draft) {
        const idx = state.scenarios.findIndex((s) => s.id === draft.scenario_id)
        if (idx >= 0) state.scenarios[idx] = { ...state.scenarios[idx], ...draft.base, steps: clone(draft.base.steps) }
        draft.applied_at = null
        persist()
      }
      return undefined as T
    }

    default:
      if (bare.startsWith('list_')) return [] as T
      if (bare.startsWith('get_')) return null as T
      return null as T
  }
}

export interface E2EWindowApi {
  state: State
  reset: (patch?: Partial<State>) => void
  seed: (patch: Partial<State>) => void
  emit: (event: string, payload?: unknown) => void
  calls: string[]
  /** mock 的 @tauri-apps/plugin-dialog open() 返回值（本地包安装等流程用）。 */
  dialogPick?: string | string[] | null
  makeProject: typeof makeProject
  makeEndpoint: typeof makeEndpoint
  makeEnvironment: typeof makeEnvironment
}

if (typeof window !== 'undefined') {
  const api: E2EWindowApi = {
    state,
    reset: (patch = {}) => {
      state = emptyState()
      Object.assign(state, patch)
      state.calls = []
      persist()
      api.state = state
    },
    seed: (patch) => {
      Object.assign(state, patch)
      persist()
      api.state = state
    },
    emit: (event, payload) => emitSync(event, payload),
    get calls() {
      return state.calls
    },
    makeProject,
    makeEndpoint,
    makeEnvironment,
  }
  ;(window as unknown as { __MIYO_E2E__?: unknown }).__MIYO_E2E__ = api
  ;(window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {
    invoke: invokeMock,
    metadata: { currentWindow: { label: 'main' } },
  }
}
