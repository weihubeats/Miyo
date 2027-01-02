<script setup lang="ts">
/**
 * ResponsePanel：响应面板。
 * - 顶栏：高对比状态栏（2xx 实心绿 / 3xx 琥珀 / 4xx-5xx 红，`201 Created`）
 *   + 耗时 / 大小 / 类型指标（同组 gap 分组，数值统一等宽字体）+ 截断徽标；
 * - 工具栏：Body/Headers/Cookies 标签 + 格式化/原始/预览 分段切换（右）
 *   + 查找（⌘F）/ 展开-收起全部 / 保存为示例 / 复制响应（最右）；
 * - 查找：顶部弹出搜索框，高亮匹配 + 上一个/下一个导航（Enter / Shift+Enter / Esc）；
 * - 主体：JSON → 可折叠树形查看器（行号 + VS Code 深色语法着色）；文本 → 行号代码视图；HTML → 沙箱预览。
 */
import { computed, onBeforeUnmount, onMounted, onUnmounted, ref, watch } from 'vue'
import { pushEscHandler } from '@/utils/escStack'
import { save as saveDialog } from '@tauri-apps/plugin-dialog'
import { useToast } from '@/composables/useToast'
import { countOccurrences, useFindInText } from '@/composables/useFindInText'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useLocaleStore } from '@/stores/locale'
import { copyText } from '@/utils/clipboard'
import { escapeHtml, highlightCode, highlightJSONText, highlightXMLText } from '@/utils/highlight'
import { formatXml, isXmlContentType } from '@/utils/xmlFormat'
import { EDITOR_INDENT } from '@/constants/editorTheme'
import { formatBytes, formatDuration } from '@/utils/format'
import FindBar from '@/components/ui/FindBar.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import JsonTree from '@/components/ui/JsonTree.vue'
import Menu, { type MenuItem } from '@/components/ui/Menu.vue'
import MethodText from '@/components/ui/MethodText.vue'
import SegmentedControl, { type SegmentOption } from '@/components/ui/SegmentedControl.vue'
import Tabs, { type TabItem } from '@/components/ui/Tabs.vue'
import Tooltip from '@/components/ui/Tooltip.vue'
import type { ExecuteResponse, RequestSnapshot } from '@/types/miyoApi.d'
import { errorText } from '@/utils/errorText'

const props = defineProps<{
  response: ExecuteResponse
  /** 正文被 IPC 预览截断（`body_omitted`）时的全文加载器：由宿主注入，
   * 不存在时复制退化为预览（测试/无 request_id 场景）。 */
  loadFullBody?: () => Promise<string | null>
  /** 该接口已保存的响应示例数量。>0 时才注册「示例」页签——
   * 由宿主持有数据，本组件只负责展示位置（内容走 #examples 插槽）。 */
  examplesCount?: number
}>()

const emit = defineEmits<{ saveExample: []; dragStart: [event: MouseEvent] }>()

const toast = useToast()
const locale = useLocaleStore()
const t = locale.t

// ---------- 状态 ----------
const activeTab = ref<'request' | 'body' | 'headers' | 'cookies' | 'scripts' | 'examples'>('body')
type ViewMode = 'pretty' | 'raw' | 'tree' | 'preview'
const viewMode = ref<ViewMode>('pretty')

const REASON_PHRASES: Record<number, string> = {
  100: 'Continue',
  101: 'Switching Protocols',
  200: 'OK',
  201: 'Created',
  202: 'Accepted',
  204: 'No Content',
  301: 'Moved Permanently',
  302: 'Found',
  304: 'Not Modified',
  400: 'Bad Request',
  401: 'Unauthorized',
  403: 'Forbidden',
  404: 'Not Found',
  405: 'Method Not Allowed',
  409: 'Conflict',
  410: 'Gone',
  422: 'Unprocessable Entity',
  429: 'Too Many Requests',
  500: 'Internal Server Error',
  502: 'Bad Gateway',
  503: 'Service Unavailable',
  504: 'Gateway Timeout',
}

const tone = computed(() => {
  const s = props.response.status
  if (s < 300) return 'ok'
  if (s < 400) return 'warn'
  return 'err'
})

const statusText = computed(() => {
  const s = props.response.status
  return `${s} ${REASON_PHRASES[s] ?? (s < 400 ? 'OK' : 'Error')}`
})

const sizeText = computed(() => formatBytes(props.response.size_bytes))

const headerRows = computed(() => props.response.headers.map(([k, v]) => ({ k, v })))

// ---------- 正文解析 ----------
// 大响应保护：超过阈值跳过 JSON 解析与树形渲染（全量 parse/渲染会冻结 UI），
// 回退为按行文本视图；行渲染按块渐进加载（每次追加 LINE_CHUNK 行）。
const PARSE_LIMIT_BYTES = 1_000_000
const LINE_CHUNK = 1000
const visibleLines = ref(LINE_CHUNK)
/** 单行渲染上限：压缩 JSON/HTML 常见「整页一行」，后端正文可达 20MB，
 * 单行全量驻留 + 高亮 + 行 key 哈希会冻结主线程，超限截断展示。 */
const MAX_RENDER_LINE = 100_000
/** 超长行跳过语法高亮与查找标记（jsonTokens 正则 / toLowerCase 都是大行上的 O(n) 主线程开销）。 */
const LINE_HIGHLIGHT_LIMIT = 10_000

/** 正文是否有非空白内容（computed 缓存：trim 是全量扫描，禁止进模板逐渲染执行）。 */
const hasBody = computed(() => props.response.body.trim() !== '')

// ---------- 请求（本次实际发出的报文，临时数据不落库） ----------
/** 旧后端 / 未经过 HTTP 引擎发送（gRPC / 手工构造）时为 null，页签不占位。 */
const request = computed<RequestSnapshot | null>(() => props.response.request ?? null)
const requestHeaderRows = computed(() =>
  (request.value?.headers ?? []).map(([k, v]) => ({ k, v })),
)
const requestCookieRows = computed(() =>
  (request.value?.cookies ?? []).map(([name, value]) => ({ name, value })),
)
/** 渲染前模板与实际 URL 一致时无对照价值，不展示。 */
const requestTemplate = computed(() => {
  const snap = request.value
  return snap?.url_template && snap.url_template !== snap.url ? snap.url_template : ''
})

watch(
  () => props.response,
  () => {
    visibleLines.value = LINE_CHUNK
    treeExpanded.value = false
    // 新响应没有请求快照时，先把页签从「请求」上撤下来（否则空白页签）。
    if (activeTab.value === 'request' && !props.response.request) activeTab.value = 'body'
  },
)

const parsed = computed<unknown | null>(() => {
  if (!hasBody.value) return null
  if (props.response.body.length > PARSE_LIMIT_BYTES) return null
  try {
    return JSON.parse(props.response.body)
  } catch {
    return null
  }
})

const isJson = computed(() => parsed.value !== null)

/** 树视图可见性：独立「Tree」模式的渲染条件（JSON 且未超渲染上限）。
 * Pretty 与 Tree 彻底分离：Pretty 永远是格式化代码视图，不再被树接管。 */
const treeVisible = computed(
  () => activeTab.value === 'body' && viewMode.value === 'tree' && isJson.value && !bodyTooLarge.value,
)

const isHtml = computed(() => props.response.content_type.toLowerCase().includes('html'))

/** XML 家族 Content-Type（application/xml、text/xml、*+xml）。 */
const isXml = computed(() => isXmlContentType(props.response.content_type))

/** Pretty 行视图的高亮语言分派：JSON 以解析成功为准（problem+json 等同样命中），
 * 其余按 MIME（XML / HTML / JS），未知类型纯文本——不把所有响应当 JSON。 */
const highlightLang = computed<'json' | 'xml' | 'html' | 'js' | 'plain'>(() => {
  if (isJson.value) return 'json'
  if (isXml.value) return 'xml'
  if (isHtml.value) return 'html'
  if (/javascript|ecmascript/i.test(props.response.content_type)) return 'js'
  return 'plain'
})

const pretty = computed(() => {
  if (parsed.value !== null) {
    return JSON.stringify(parsed.value, null, EDITOR_INDENT)
  }
  // XML（含 *+xml）：Pretty 模式缩进重排，压缩单行报文展开为可读结构；
  // 失败（残缺报文 / 超限）回退原文。Raw 视图不受影响。
  if (isXml.value && props.response.body.length <= PARSE_LIMIT_BYTES) {
    try {
      return formatXml(props.response.body)
    } catch {
      return props.response.body
    }
  }
  return props.response.body
})

/** 内容类型支持「预览」：HTML（沙箱 iframe）与图片（data URL）——渲染分支
 *  实际只覆盖这两类，正则必须与渲染能力一致，否则 Preview 点开只有「无法预览」。 */
const isPreviewable = computed(() =>
  /^(text\/html|image\/)/i.test(props.response.content_type),
)
const isImage = computed(() => props.response.content_type.toLowerCase().startsWith('image/'))

/** 行数上限：后端最多放行 20MB 响应体，全量 split 会产生数十万行字符串驻留内存。 */
const LINE_LIMIT = 100_000

function splitLines(text: string): { lines: string[]; truncated: boolean; longLine: boolean } {
  const lines = text.split('\n', LINE_LIMIT + 1)
  let truncated = false
  if (lines.length > LINE_LIMIT) {
    lines.length = LINE_LIMIT
    truncated = true
  }
  // 单行截断：压缩 JSON/HTML 往往整页一行（可达 20MB），该行进高亮/查找/行 key
  // 都是主线程 O(n) 开销，先截到 MAX_RENDER_LINE 再进渲染管线。
  let longLine = false
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].length > MAX_RENDER_LINE) {
      lines[i] = lines[i].slice(0, MAX_RENDER_LINE)
      longLine = true
    }
  }
  return { lines, truncated, longLine }
}

/**
 * 切分懒计算：原来两个全量 split 无论当前是否可见都执行
 *（20MB body → 数十万行字符串 ×2 份驻留）。
 */
const prettySplit = computed(() => {
  if (viewMode.value !== 'pretty' || activeTab.value !== 'body')
    return { lines: [] as string[], truncated: false, longLine: false }
  return splitLines(pretty.value)
})
const rawSplit = computed(() => {
  if (activeTab.value !== 'body') return { lines: [] as string[], truncated: false, longLine: false }
  // raw 视图与 preview 回退（非 html 按 raw 文本查）才需要行数组。
  if (viewMode.value !== 'raw' && !(viewMode.value === 'preview' && !isHtml.value))
    return { lines: [] as string[], truncated: false, longLine: false }
  return splitLines(props.response.body)
})

const prettyLines = computed(() => prettySplit.value.lines)
const rawLines = computed(() => rawSplit.value.lines)
const shownPrettyLines = computed(() => prettyLines.value.slice(0, visibleLines.value))
const shownRawLines = computed(() => rawLines.value.slice(0, visibleLines.value))
const hasMorePretty = computed(() => prettyLines.value.length > visibleLines.value)
const hasMoreRaw = computed(() => rawLines.value.length > visibleLines.value)
const bodyTooLarge = computed(() => props.response.body.length > PARSE_LIMIT_BYTES)
/** 行数组截断提示：超大响应全量 split 会产生数十万行字符串驻留内存。 */
const linesTruncated = computed(() => rawSplit.value.truncated || prettySplit.value.truncated)
/** 超长单行截断提示（与行数截断口径不同，分开提示）。 */
const longLinesTruncated = computed(() => rawSplit.value.longLine || prettySplit.value.longLine)
function showMoreLines(): void {
  visibleLines.value += LINE_CHUNK
}

// ---------- Cookies（由 set-cookie 响应头解析） ----------
interface Cookie {
  name: string
  value: string
  domain: string
  path: string
  expires: string
  httpOnly: boolean
  secure: boolean
  sameSite: string
}

const cookies = computed<Cookie[]>(() => {
  const out: Cookie[] = []
  for (const [k, v] of props.response.headers) {
    if (k.toLowerCase() !== 'set-cookie') continue
    const parts = v.split(';').map((s) => s.trim())
    const [nv, ...attrs] = parts
    const eq = nv.indexOf('=')
    const cookie: Cookie = {
      name: eq > 0 ? nv.slice(0, eq).trim() : nv,
      value: eq > 0 ? nv.slice(eq + 1).trim() : '',
      domain: '',
      path: '',
      expires: '',
      httpOnly: false,
      secure: false,
      sameSite: '',
    }
    for (const a of attrs) {
      const i = a.indexOf('=')
      const key = (i > 0 ? a.slice(0, i) : a).toLowerCase()
      const val = i > 0 ? a.slice(i + 1).trim() : 'true'
      if (key === 'domain') cookie.domain = val
      else if (key === 'path') cookie.path = val
      else if (key === 'expires') cookie.expires = val
      else if (key === 'httponly') cookie.httpOnly = true
      else if (key === 'secure') cookie.secure = true
      else if (key === 'samesite') cookie.sameSite = val
    }
    out.push(cookie)
  }
  return out
})

// ---------- 脚本运行摘要（pre/post；无脚本时为空，页签不显示） ----------
const scriptSummaries = computed(() => props.response.scripts ?? [])
const scriptTestCount = computed(() =>
  scriptSummaries.value.reduce((n, s) => n + s.tests.length, 0),
)

const responseTabs = computed<TabItem[]>(() => [
  { key: 'body', label: t('response.tabBody') },
  { key: 'headers', label: t('response.tabHeaders'), count: headerRows.value.length },
  { key: 'cookies', label: t('response.tabCookies'), count: cookies.value.length },
  // 「响应示例」是本接口的历史响应存档：有才显示，避免空页签占位。
  // 内容由宿主经 #examples 插槽注入，本组件不持有其数据。
  ...(props.examplesCount && props.examplesCount > 0
    ? [{ key: 'examples', label: t('response.tabExamples'), count: props.examplesCount }]
    : []),
  // 「脚本」页签：本次请求带脚本运行摘要（断言 + console）时才显示。
  ...(scriptSummaries.value.length
    ? [
        {
          key: 'scripts',
          label: t('response.tabScripts'),
          count: scriptTestCount.value || undefined,
        },
      ]
    : []),
  // 「请求」置末：主视图以响应为主，实际发出报文是排查时的补充信息（无快照不占位）。
  ...(request.value ? [{ key: 'request', label: t('response.tabRequest') }] : []),
])

// ---------- 操作 ----------
/** 复制源：preview/raw 用原始 body；pretty 用格式化文本，树接管（大响应跳过
 *  stringify，pretty 为空串）时显式回退原始 body——不依赖「空串魔法值」。 */
const copySource = computed(() => {
  if (viewMode.value === 'raw' || viewMode.value === 'preview') return props.response.body
  return treeVisible.value ? props.response.body : pretty.value || props.response.body
})

async function copyBody(): Promise<void> {
  let text = copySource.value
  if (props.response.body_omitted) {
    // IPC 只传了预览，先取全文再复制；缓存过期则回退预览并警告。
    const full = props.loadFullBody ? await props.loadFullBody() : null
    if (full != null) text = full
    else toast.warning(t('response.previewCapped'))
  }
  const ok = await copyText(text)
  if (ok) toast.success(t('response.copied'))
  else toast.error(t('response.copyFail'))
}

const api = useMiyoApi()

/** 由 Content-Type 猜下载扩展名（猜不出落 .txt）。 */
function extOf(contentType: string): string {
  const ct = contentType.toLowerCase()
  if (ct.includes('json')) return 'json'
  if (ct.includes('html')) return 'html'
  if (ct.includes('xml')) return 'xml'
  if (ct.includes('yaml')) return 'yaml'
  if (ct.includes('csv')) return 'csv'
  if (ct.startsWith('image/png')) return 'png'
  if (ct.startsWith('image/jpeg')) return 'jpg'
  if (ct.startsWith('image/gif')) return 'gif'
  if (ct.startsWith('image/svg')) return 'svg'
  if (ct.startsWith('image/webp')) return 'webp'
  if (ct.includes('pdf')) return 'pdf'
  if (ct.includes('zip')) return 'zip'
  return 'txt'
}

/** 保存响应体到磁盘（原生保存框 + save_text_file 落盘；正文被 IPC 截断时
 *  先按 request_id 取全文，缓存过期则降级保存预览并提示）。 */
const downloading = ref(false)
async function downloadBody(): Promise<void> {
  if (downloading.value) return
  downloading.value = true
  try {
    let text = props.response.body
    if (props.response.body_omitted) {
      const full = props.loadFullBody ? await props.loadFullBody() : null
      if (full != null) text = full
      else toast.warning(t('response.previewCapped'))
    }
    const ext = extOf(props.response.content_type)
    const suggested = `response-${props.response.status}-${Date.now()}.${ext}`
    const path = await saveDialog({ defaultPath: suggested, title: t('response.downloadBody') })
    if (!path) return
    await api.writeTextFile(path, text)
    toast.success(t('response.downloaded'), { message: path })
  } catch (err) {
    toast.error(t('response.downloadFail'), {
      message: errorText(err),
    })
  } finally {
    downloading.value = false
  }
}

const MODE_OPTIONS = computed<SegmentOption[]>(() => [
  { value: 'pretty', label: t('response.pretty'), icon: 'list' },
  { value: 'raw', label: t('response.raw'), icon: 'code' },
  // Tree 仅对可解析的 JSON 提供（树查看器只吃结构化数据）；非 JSON 时整个选项不出现
  ...(isJson.value && !bodyTooLarge.value
    ? [{ value: 'tree' as const, label: t('response.tree'), icon: 'network' as const }]
    : []),
  ...(isPreviewable.value ? [{ value: 'preview', label: t('response.preview'), icon: 'eye' as const }] : []),
])

/** 响应类型不支持预览 / 树时，强制退回「格式化」，避免残留无效模式状态。 */
watch(viewMode, (m) => {
  if (m === 'preview' && !isPreviewable.value) viewMode.value = 'pretty'
  if (m === 'tree' && !(isJson.value && !bodyTooLarge.value)) viewMode.value = 'pretty'
})

// ---------- 查找（Find in Response） ----------
// 状态机（开关 / 防抖 / 激活序号 / 导航）走 composables/useFindInText；
// 计数保持本视图口径：树视图由 JsonTree 上报 treeTotal，行视图本地统计。
const treeTotal = ref(0)

/** 行视图（rp-lines）当前渲染的行；仅按实际可见行计数，保证大响应不卡顿。 */
const searchLines = computed(() => {
  if (!searchQuery.value) return []
  if (viewMode.value === 'raw') return shownRawLines.value
  if (viewMode.value === 'preview') return isHtml.value ? [] : shownRawLines.value
  return shownPrettyLines.value
})

function countIn(text: string): number {
  // 超长行不参与查找计数（与高亮降级同口径，避免对大行逐次 toLowerCase 全量扫）。
  if (text.length > LINE_HIGHLIGHT_LIMIT) return 0
  return countOccurrences(text, searchQuery.value)
}

const textTotal = computed(() => searchLines.value.reduce((n, ln) => n + countIn(ln), 0))

const total = computed(() =>
  treeVisible.value ? treeTotal.value : textTotal.value,
)

const {
  findOpen,
  query,
  searchQuery,
  activeMatch,
  nextMatch,
  prevMatch,
  closeFind,
  toggleFind,
} = useFindInText(total, {
  onClose: () => {
    treeTotal.value = 0
  },
})

/** 行视图文本高亮：转义原文并用 <mark> 包裹所有匹配。 */
function highlightText(raw: string, q: string): string {
  if (!q) return escapeHtml(raw)
  const lower = raw.toLowerCase()
  const ql = q.toLowerCase()
  let out = ''
  let from = 0
  for (;;) {
    const idx = lower.indexOf(ql, from)
    if (idx === -1) {
      out += escapeHtml(raw.slice(from))
      return out
    }
    out += escapeHtml(raw.slice(from, idx))
    out += `<mark class="rp-find-mark">${escapeHtml(raw.slice(idx, idx + q.length))}</mark>`
    from = idx + q.length
  }
}

/**
 * Pretty 行视图：按 highlightLang 分派语法高亮 + 查找标记。
 * JSON / XML / HTML 与请求侧共用同一分词器与 --tok-* 主题（utils/highlight.ts）；
 * JS 走代码生成高亮器（highlightCode 无查找 mark 叠加，计数不受影响）；
 * 未知类型纯转义。
 */
function highlightPrettyText(raw: string, q: string): string {
  switch (highlightLang.value) {
    case 'json':
      return highlightJSONText(raw, q)
    case 'xml':
    case 'html':
      // 同一标签高亮器：标签名 / 属性值 / 注释着色，对 HTML 同样成立
      return highlightXMLText(raw, q)
    case 'js':
      return highlightCode('js', raw)
    default:
      return q ? highlightText(raw, q) : escapeHtml(raw)
  }
}

/**
 * 超大行数时关闭逐行 JSON 正则高亮（每行一次正则 + 转义，上万行即掉帧），
 * 降级为纯文本 + 查找标记。
 */
const prettyHighlightOff = computed(() => prettyLines.value.length > 5000)

/** 行视图行对象：稳定 key + 已算好的高亮 HTML。 */
interface LineRow {
  n: number
  key: string
  html: string
  /** 原始行文本（行级复制用；与高亮 html 同源）。 */
  text: string
}

/**
 * 行 key：行号 + 内容哈希（FNV-1a）+ 长度。
 * 原来用索引当 key，新响应 / 增行时 Vue 会复用错位的 DOM；内容进 key 后
 * 只有真正变化的行会被复用，且重复内容行靠行号区分。哈希只在行数组或
 * 高亮输入变化时算一次（computed 缓存），不进每次渲染。
 */
function rowKey(index: number, text: string): string {
  let h = 0x811c9dc5
  // 只哈希前 4KB：行内容已可能达 100KB，全量哈希在大行上是纯主线程开销；
  // key 已含行号 + 长度，截断哈希不引入复用歧义。
  const n = Math.min(text.length, 4096)
  for (let i = 0; i < n; i++) {
    h ^= text.charCodeAt(i)
    h = Math.imul(h, 0x01000193)
  }
  return `${index}:${(h >>> 0).toString(36)}:${text.length}`
}

/**
 * 行高亮提升为 computed：模板里原来每次重渲染（切查找、折叠、activeMatch
 * 变化……）都对所有可见行重跑 escape + 正则；现在只在行数组 / 查找词 /
 * 高亮开关变化时重算一次，渲染直接读缓存。
 */
const prettyRows = computed<LineRow[]>(() => {
  const q = searchQuery.value
  const off = prettyHighlightOff.value
  return shownPrettyLines.value.map((ln, i) => ({
    n: i + 1,
    key: rowKey(i, ln),
    // 超长行纯转义（跳过 JSON 分词与查找标记，见 LINE_HIGHLIGHT_LIMIT）。
    html:
      ln.length > LINE_HIGHLIGHT_LIMIT
        ? escapeHtml(ln)
        : off
          ? highlightText(ln, q)
          : highlightPrettyText(ln, q),
    text: ln,
  }))
})

const rawRows = computed<LineRow[]>(() => {
  const q = searchQuery.value
  return shownRawLines.value.map((ln, i) => ({
    n: i + 1,
    key: rowKey(i, ln),
    html: ln.length > LINE_HIGHLIGHT_LIMIT ? escapeHtml(ln) : highlightText(ln, q),
    text: ln,
  }))
})

/** 行级复制：hover 行内复制按钮（JSONPath 精确复制走 tree 视图行悬停）。 */
async function copyLine(text: string): Promise<void> {
  const ok = await copyText(text)
  if (ok) toast.success(t('response.copied'))
  else toast.error(t('response.copyFail'))
}

/** ⌘F / Ctrl+F 打开查找（输入框内不拦截）；Esc 退出全屏走 escStack（见下）。 */
function onWindowKeydown(e: KeyboardEvent): void {
  if (!(e.metaKey || e.ctrlKey) || e.key.toLowerCase() !== 'f') return
  if (activeTab.value !== 'body' || !hasBody.value) return
  const target = e.target as HTMLElement | null
  if (
    target &&
    (target.tagName === 'INPUT' ||
      target.tagName === 'TEXTAREA' ||
      target.isContentEditable)
  ) {
    return
  }
  e.preventDefault()
  findOpen.value = true
}

const treeRef = ref<{ expandAll: () => void; collapseAll: () => void } | null>(null)

/** 展开/收起全部合并为单切换按钮：记录当前树状态决定动作与图标方向。 */
const treeExpanded = ref(false)
function toggleTreeAll(): void {
  if (treeExpanded.value) {
    treeRef.value?.collapseAll()
    treeExpanded.value = false
  } else {
    treeRef.value?.expandAll()
    treeExpanded.value = true
  }
}

// ---------- 折叠 ----------
/** 折叠状态：只保留状态栏，正文区整体收起（面板随之收缩，剩余空间由响应区布局接管）。 */
const collapsed = ref(false)

function toggleCollapsed(): void {
  collapsed.value = !collapsed.value
}

// ---------- 自动换行（行视图：Pretty / Raw） ----------
// 默认换行（延续旧渲染习惯）；关闭后 white-space: pre + 容器横向滚动。
const WRAP_KEY = 'miyo.resp-wrap'
const wrapLines = ref(((): boolean => {
  try {
    return localStorage.getItem(WRAP_KEY) !== '0'
  } catch {
    return true
  }
})())

function toggleWrap(): void {
  wrapLines.value = !wrapLines.value
  try {
    localStorage.setItem(WRAP_KEY, wrapLines.value ? '1' : '0')
  } catch {
    // 存储不可用仅丢持久化
  }
}

/** 行视图开关是否可见（Pretty / Raw 行视图 + 有正文）。 */
const wrapToggleVisible = computed(
  () => activeTab.value === 'body' && hasBody.value && (viewMode.value === 'pretty' || viewMode.value === 'raw'),
)

// ---------- 全屏（响应面板 fixed 覆盖编辑器；祖先链无 transform，fixed 可靠） ----------
const fullscreen = ref(false)

/**
 * 全屏 Esc 接 escStack：抽屉/弹层内开全屏时，Esc 先退全屏不关宿主弹层
 * （原先 window 直听会双轨穿透——规范见 docs/NAVIGATION.md 弹层层级语义）。
 */
let offFullscreenEsc: (() => void) | null = null
watch(fullscreen, (on) => {
  offFullscreenEsc?.()
  offFullscreenEsc = on
    ? pushEscHandler(() => {
      fullscreen.value = false
    })
    : null
})
onBeforeUnmount(() => offFullscreenEsc?.())

function toggleFullscreen(): void {
  fullscreen.value = !fullscreen.value
}

// ---------- 更多菜单（低频操作收纳：复制 / 保存示例 / 下载 / 树展开 / 全屏） ----------
const moreMenu = ref<InstanceType<typeof Menu> | null>(null)

function openMoreMenu(event: MouseEvent): void {
  const items: MenuItem[] = [
    { key: 'save-example', label: t('response.saveExample'), icon: 'save' },
  ]
  if (treeVisible.value) {
    items.push({
      key: 'tree-all',
      label: treeExpanded.value ? t('response.collapseAll') : t('response.expandAll'),
      icon: 'list',
    })
  }
  items.push({
    key: 'fullscreen',
    label: fullscreen.value ? t('response.exitFullscreen') : t('response.fullscreen'),
    icon: 'maximize-2',
  })
  moreMenu.value?.openAt(event.currentTarget as HTMLElement, items, 'right')
}

function onMoreMenuSelect(item: MenuItem): void {
  if (item.key === 'save-example') emit('saveExample')
  else if (item.key === 'tree-all') toggleTreeAll()
  else if (item.key === 'fullscreen') toggleFullscreen()
}

onMounted(() => window.addEventListener('keydown', onWindowKeydown))
onUnmounted(() => {
  window.removeEventListener('keydown', onWindowKeydown)
})
</script>

<template>
  <!-- 全屏时 Teleport 到 body：脱离工作区布局的层叠压制（top-bar / 页签行 /
       编辑器栏会盖住原位 fixed 面板，v0.0.61 用户实测）；非全屏原位渲染。 -->
  <Teleport to="body" :disabled="!fullscreen">
  <div class="rp" :class="[`tone-${tone}`, { collapsed, fullscreen }]">
    <!-- 第一层：执行信息（状态 / 耗时 / 大小 / 类型）+ 面板级操作 -->
    <div class="rp-toolbar">
      <Tabs
        v-show="!collapsed"
        v-model="activeTab"
        :tabs="responseTabs"
        size="sm"
        class="rp-inline-tabs"
      />
      <span class="rp-toolbar-spacer"></span>
      <div class="rp-metrics">
        <span class="rp-status">
          <Icon name="dot" :size="8" /> {{ statusText }}
        </span>
        <span class="rp-meta">
          <span class="rp-meta-label">{{ t('response.duration') }}</span>
          <span class="rp-meta-value"><Icon name="clock" :size="14" /> {{ formatDuration(response.duration_ms) }}</span>
        </span>
        <span class="rp-meta">
          <span class="rp-meta-label">{{ t('response.size') }}</span>
          <span class="rp-meta-value"><Icon name="package" :size="14" /> {{ sizeText }}</span>
        </span>
        <span v-if="response.content_type" class="rp-type">{{ response.content_type }}</span>
        <span v-if="response.truncated" class="rp-truncated" :title="t('response.truncatedHint')">{{ t('response.truncated') }}</span>
      </div>
      <!-- 全屏态：退出全屏按钮常驻（原入口只在「更多」菜单里，不可发现——用户实测）；
           Esc 也可退出。复用 jsonEditor.exitFullscreen 文案（含 Esc 提示）。 -->
      <template v-if="fullscreen">
        <Tooltip :content="t('jsonEditor.exitFullscreen')" placement="bottom">
          <IconButton
            class="rp-icon-btn"
            name="minimize-2"
            :size="13"
            :label="t('jsonEditor.exitFullscreen')"
            @click="toggleFullscreen"
          />
        </Tooltip>
      </template>
      <template v-else>
        <Tooltip :content="collapsed ? t('response.expand') : t('response.collapse')" placement="bottom">
          <IconButton
            class="rp-icon-btn"
            :name="collapsed ? 'chevron-down' : 'chevron-up'"
            :size="13"
            :label="collapsed ? t('response.expand') : t('response.collapse')"
            @click="toggleCollapsed"
          />
        </Tooltip>
        <!-- 面板高度拖拽把手（视觉 affordance）：按下向宿主上报，拖拽热区仍在整条分割带 -->
        <span
          class="rp-drag-grip"
          aria-hidden="true"
          :title="t('editor.splitterHint')"
          @mousedown="emit('dragStart', $event as MouseEvent)"
        >
          <Icon name="chevrons-up-down" :size="14" />
        </span>
      </template>
    </div>

    <!-- 第二层：内容页签 + 视图模式 + 行内操作（低频操作收进「更多」菜单） -->
    <div v-show="!collapsed" class="rp-subtoolbar">
      <SegmentedControl
        v-if="activeTab === 'body'"
        class="rp-mode-seg"
        :model-value="viewMode"
        :options="MODE_OPTIONS"
        size="sm"
        @update:model-value="viewMode = $event as ViewMode"
      />
      <span class="rp-toolbar-spacer"></span>
      <span class="rp-actions">
        <Tooltip
          v-if="wrapToggleVisible"
          :content="t('response.wrap')"
          placement="bottom"
        >
          <IconButton
            class="rp-icon-btn"
            name="text-wrap"
            :size="15"
            :class="{ active: wrapLines }"
            :label="t('response.wrap')"
            @click="toggleWrap"
          />
        </Tooltip>
        <Tooltip :content="t('response.findHint')" placement="bottom">
          <IconButton
            class="rp-icon-btn"
            name="search"
            :size="16"
            :class="{ active: findOpen }"
            :label="t('response.findHint')"
            @click="toggleFind"
          />
        </Tooltip>
        <Tooltip :content="t('response.copyBody')" placement="bottom">
          <IconButton
            class="rp-icon-btn"
            name="copy"
            :size="16"
            :label="t('response.copyBody')"
            @click="copyBody"
          />
        </Tooltip>
        <Tooltip :content="t('response.downloadBody')" placement="bottom">
          <IconButton
            class="rp-icon-btn"
            name="download"
            :size="16"
            :disabled="downloading"
            :label="t('response.downloadBody')"
            @click="downloadBody"
          />
        </Tooltip>
        <Tooltip :content="t('common.moreActions')" placement="bottom">
          <IconButton
            class="rp-icon-btn"
            name="more-horizontal"
            :size="15"
            :label="t('common.moreActions')"
            @click="openMoreMenu"
          />
        </Tooltip>
      </span>
    </div>

    <!-- 本次实际发出的请求报文（Apifox「实际请求」同款）：
         只读展示，随响应临时返回、不落库；无快照时不渲染（页签同步隐藏）。 -->
    <div v-show="!collapsed" v-if="activeTab === 'request' && request" class="rp-scroll">
      <div class="rp-req-line">
        <MethodText :method="request.method" />
        <span class="rp-req-url">{{ request.url }}</span>
      </div>
      <p v-if="requestTemplate" class="rp-req-template">
        {{ t('response.reqTemplate') }}: <span class="rp-req-template-val">{{ requestTemplate }}</span>
      </p>

      <div class="rp-section">
        {{ t('response.reqHeaders') }}
        <span class="rp-section-count">{{ requestHeaderRows.length }}</span>
      </div>
      <div v-for="(h, i) in requestHeaderRows" :key="`h${i}`" class="rp-header-row">
        <span class="rp-header-key">{{ h.k }}</span>
        <span class="rp-header-val">{{ h.v }}</span>
      </div>
      <p v-if="!requestHeaderRows.length" class="rp-empty">{{ t('response.reqNoHeaders') }}</p>

      <div class="rp-section">
        {{ t('response.reqCookies') }}
        <span class="rp-section-count">{{ requestCookieRows.length }}</span>
        <span class="rp-section-hint">{{ t('response.reqCookiesHint') }}</span>
      </div>
      <div v-for="(c, i) in requestCookieRows" :key="`c${i}`" class="rp-header-row">
        <span class="rp-header-key">{{ c.name }}</span>
        <span class="rp-header-val">{{ c.value }}</span>
      </div>
      <p v-if="!requestCookieRows.length" class="rp-empty">{{ t('response.reqNoCookies') }}</p>

      <div class="rp-section">{{ t('response.reqBody') }}</div>
      <p v-if="request.body_omitted" class="rp-note">{{ t('response.reqBodyTruncated') }}</p>
      <pre v-if="request.body" class="rp-req-body">{{ request.body }}</pre>
      <p v-else class="rp-empty">{{ t('response.reqNoBody') }}</p>
    </div>

    <div v-show="!collapsed" v-if="activeTab === 'body'" class="rp-body">
      <FindBar
        v-if="findOpen && hasBody"
        v-model:query="query"
        :index="activeMatch"
        :total="total"
        @prev="prevMatch"
        @next="nextMatch"
        @close="closeFind"
      />
      <div class="rp-scroll">
        <p v-if="bodyTooLarge" class="rp-note">
          {{ t('response.tooLarge') }}
        </p>
        <p v-if="linesTruncated" class="rp-note">{{ t('response.linesTruncated') }}</p>
        <p v-if="longLinesTruncated" class="rp-note">{{ t('response.lineTooLong') }}</p>
        <p v-if="!hasBody" class="rp-empty">{{ t('response.emptyBody') }}</p>
        <JsonTree
          v-else-if="viewMode === 'tree' && isJson"
          ref="treeRef"
          :data="parsed"
          :query="treeVisible ? searchQuery : ''"
          :active-match="activeMatch"
          @match-count="treeTotal = $event"
        />
        <div v-else-if="viewMode === 'pretty'" class="rp-lines" :class="{ nowrap: !wrapLines }">
          <div v-for="row in prettyRows" :key="row.key" class="rp-line">
            <span class="rp-line-gutter">{{ row.n }}</span>
            <span class="rp-line-text" v-html="row.html"></span>
            <button class="rp-line-copy" type="button" :title="t('response.copyLine')" @click="copyLine(row.text)">
              <Icon name="copy" :size="11" />
            </button>
          </div>
          <button
            v-if="hasMorePretty"
            class="rp-more"
            type="button"
            @click="showMoreLines"
          >
            {{ t('response.showMore', { shown: visibleLines, total: prettyLines.length }) }}
          </button>
        </div>
        <div v-else-if="viewMode === 'raw'" class="rp-lines" :class="{ nowrap: !wrapLines }">
          <div v-for="row in rawRows" :key="row.key" class="rp-line">
            <span class="rp-line-gutter">{{ row.n }}</span>
            <span class="rp-line-text" v-html="row.html"></span>
            <button class="rp-line-copy" type="button" :title="t('response.copyLine')" @click="copyLine(row.text)">
              <Icon name="copy" :size="11" />
            </button>
          </div>
          <button v-if="hasMoreRaw" class="rp-more" type="button" @click="showMoreLines">
            {{ t('response.showMore', { shown: visibleLines, total: rawLines.length }) }}
          </button>
        </div>
        <iframe
          v-else-if="isHtml && !bodyTooLarge"
          class="rp-frame"
          sandbox="allow-same-origin"
          :srcdoc="response.body"
          :title="t('response.previewTitle')"
        ></iframe>
        <img
          v-else-if="isImage"
          class="rp-frame rp-preview-img"
          :src="`data:${response.content_type};base64,${response.body}`"
          :alt="t('response.imageAlt')"
        />
        <div v-else class="rp-preview-note">{{ t('response.noPreview') }}</div>
      </div>
    </div>

    <div v-show="!collapsed" v-else-if="activeTab === 'headers'" class="rp-scroll">
      <div v-for="(h, i) in headerRows" :key="i" class="rp-header-row">
        <span class="rp-header-key">{{ h.k }}</span>
        <span class="rp-header-val">{{ h.v }}</span>
      </div>
      <p v-if="!headerRows.length" class="rp-empty">{{ t('response.noHeaders') }}</p>
    </div>

    <div v-show="!collapsed" v-else-if="activeTab === 'cookies'" class="rp-scroll">
      <div v-for="(c, i) in cookies" :key="i" class="rp-cookie">
        <div class="rp-cookie-top">
          <span class="rp-cookie-name">{{ c.name }}</span>
          <span class="rp-cookie-value">{{ c.value }}</span>
          <span class="rp-cookie-flags">
            <span v-if="c.secure" class="rp-flag">Secure</span>
            <span v-if="c.httpOnly" class="rp-flag">HttpOnly</span>
            <span v-if="c.sameSite" class="rp-flag">{{ c.sameSite }}</span>
          </span>
        </div>
        <div v-if="c.domain || c.path || c.expires" class="rp-cookie-meta">
          <span v-if="c.domain">{{ t('response.cookieDomain', { v: c.domain }) }}</span>
          <span v-if="c.path">{{ t('response.cookiePath', { v: c.path }) }}</span>
          <span v-if="c.expires">{{ t('response.cookieExpires', { v: c.expires }) }}</span>
        </div>
      </div>
      <p v-if="!cookies.length" class="rp-empty">{{ t('response.noCookies') }}</p>
    </div>

    <!-- 脚本运行摘要：pre/post 两段各一张卡，断言逐条 pass/fail + console 输出 -->
    <div v-show="!collapsed" v-else-if="activeTab === 'scripts'" class="rp-scroll">
      <div v-for="(s, i) in scriptSummaries" :key="`${s.phase}-${i}`" class="script-card">
        <div class="script-card-head">
          <span class="script-phase">{{
            s.phase === 'pre_request' ? t('scripts.phasePre') : t('scripts.phasePost')
          }}</span>
          <span
            v-if="s.tests.length"
            class="script-count"
            :class="{ 'script-count-fail': s.tests.some((x) => !x.passed) }"
          >
            {{
              t('scripts.testCount', {
                pass: s.tests.filter((x) => x.passed).length,
                total: s.tests.length,
              })
            }}
          </span>
        </div>
        <p v-if="s.error" class="script-error">{{ s.error }}</p>
        <ul v-if="s.tests.length" class="script-tests">
          <li v-for="(test, j) in s.tests" :key="j" class="script-test" :class="{ fail: !test.passed }">
            <span class="script-dot" aria-hidden="true"></span>
            <span class="script-test-name">{{ test.name }}</span>
            <span v-if="test.error" class="script-test-err">{{ test.error }}</span>
          </li>
        </ul>
        <pre v-if="s.logs.length" class="script-logs">{{ s.logs.join('\n') }}</pre>
      </div>
    </div>

    <!-- 响应示例：内容由宿主持有（#examples 插槽），本组件只提供页签与滚动容器 -->
    <div v-show="!collapsed" v-else-if="activeTab === 'examples'" class="rp-scroll">
      <slot name="examples" />
    </div>

    <Menu ref="moreMenu" @select="onMoreMenuSelect" />
  </div>
  </Teleport>
</template>

<style scoped>
.rp {
  border: 1px solid var(--border-panel);
  /* 顶边细线即请求/响应边界（分割条已无视觉元素，white/8 档细线） */
  border-radius: var(--radius-md);
  background: var(--bg-card);
  box-shadow: var(--shadow-panel);
  overflow: hidden;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.rp.tone-err {
  border-color: var(--danger-border);
}
/* 折叠时只保留状态栏，面板收缩为内容高度 */
.rp.collapsed {
  height: auto;
}

/* 全屏：Teleport 到 body 后 fixed 全出血覆盖视口（原位渲染会被工作区 chrome
 * 的层叠上下文压住，v0.0.61 用户实测）；Esc / 菜单退出。
 * inset 必须为 0：此前 14px 四周留缝，底层 chrome 从缝里渗出（用户实测截图）；
 * macOS 主窗交通灯左缘预留见 style.css 全局规则。
 * 层级取 --z-overlay：覆盖工作区 chrome，低于 Toast（阶梯见 style.css）。 */
.rp.fullscreen {
  position: fixed;
  inset: 0;
  z-index: var(--z-overlay);
  height: auto;
  border: none;
  border-radius: 0;
  box-shadow: none;
}

/* ---- 两层工具栏 ----
 * 第一层 = 执行信息（状态/耗时/大小/类型）+ 面板折叠与拖拽把手；
 * 第二层 = 内容页签 + 视图模式 + 行内操作。横向节奏统一 12px。 */
.rp-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 34px;
  padding: 2px 12px;
  border-bottom: 1px solid var(--border);
  background: transparent;
  flex-shrink: 0;
  overflow: hidden;
}

.rp-subtoolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  min-height: 34px;
  padding: 2px 12px;
  border-bottom: 1px solid var(--border);
  background: transparent;
  flex-shrink: 0;
  overflow: hidden;
}
.rp.collapsed .rp-subtoolbar {
  display: none;
}

.rp-inline-tabs {
  flex-shrink: 0;
}
.rp-inline-tabs :deep(.tabs) {
  border-bottom: none;
}
.rp-inline-tabs :deep(.tab) {
  height: 28px;
}

.rp-toolbar-spacer {
  flex: 1 1 auto;
  min-width: 8px;
}

.rp-mode-seg {
  flex-shrink: 0;
}

/* 状态：小圆点 + 同色数值/文本（无色块底，视觉负担最小） */
.rp-status {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 2px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-weight: 600;
  font-size: var(--fs-xs);
  font-family: var(--font-mono);
  line-height: 1.4;
  letter-spacing: 0.02em;
}
.rp.tone-ok .rp-status {
  color: var(--success);
  background: var(--success-tint);
}
.rp.tone-warn .rp-status {
  color: var(--warning);
  background: var(--warning-tint);
}
.rp.tone-err .rp-status {
  color: var(--danger);
  background: var(--danger-tint);
}

/* 指标组：状态徽章 + 耗时/大小/类型 同组 flex items-center gap-3（12px），随 flex 居中同一水平轴线 */
.rp-metrics {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}

.rp-meta {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
}

/* 指标明暗对比：标签 text-3 档；数值统一 mono / text-xs / medium / text-value 档（深 zinc-300·浅 zinc-600） */
.rp-meta-label {
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.rp-meta-value {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-xs);
  font-family: var(--font-mono);
  font-weight: 500;
  color: var(--text-value);
}
.rp-meta-value svg {
  color: var(--accent);
  opacity: 0.9;
}

.rp-type {
  min-width: 0;
  font-size: var(--fs-xs);
  font-family: var(--font-mono);
  font-weight: 500;
  color: var(--text-value);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.rp-truncated {
  flex-shrink: 0;
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--warning);
  background: var(--warning-tint);
}

/* 最右操作区（纯图标按钮，自带 Tooltip）；与分段切换的间距由工具栏 gap 统一 */
.rp-actions {
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 4px;
}

/* 面板高度拖拽把手（工具栏最右）：按下上报宿主开拖，拖拽热区仍覆盖整条分割带 */
.rp-drag-grip {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: var(--radius-sm);
  color: var(--text-3);
  cursor: row-resize;
  transition:
    background var(--dur) var(--ease),
    color var(--dur) var(--ease);
}
.rp-drag-grip:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
/* 响应工具栏图标按钮：视觉收敛到全局 IconButton，仅留强调色与激活态 */
.rp-icon-btn svg {
  color: var(--accent);
}
.rp-icon-btn.active {
  color: var(--accent);
  background: var(--accent-tint);
}

/* ---- 查找 ---- */
:deep(.rp-find-mark) {
  background: var(--accent-tint);
  color: inherit;
  border-radius: 2px;
  padding: 0 1px;
}

/* ---- 正文区 ---- */
.rp-body {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
}

/* 响应正文 = 输出代码块：圆角卡片 + 半透边框 + 代码底色 */
.rp-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  margin: 0 12px 12px;
  border: 1px solid var(--border-editor);
  border-radius: var(--radius);
  background: var(--bg-code);
  padding: 8px 0;
}

.rp-lines {
  font-family: var(--font-mono);
  /* 与请求 Body 编辑器（JsonEditor）同一字号档，行高同 1.55——两侧并排无差异 */
  font-size: var(--fs-sm);
  line-height: 1.55;
}

.rp-line {
  display: flex;
  align-items: flex-start;
  min-width: 0;
  white-space: pre-wrap;
  word-break: break-all;
  color: var(--text-1);
}

/* 行级复制按钮：hover 显示（不抢正文空间），绝对定位不参与折行 */
.rp-line {
  position: relative;
}
.rp-line-copy {
  position: absolute;
  right: 2px;
  top: 1px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  flex: none;
  border: none;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  color: var(--text-3);
  cursor: pointer;
  opacity: 0;
  transition: opacity var(--dur) var(--ease), color var(--dur) var(--ease);
}
.rp-line:hover .rp-line-copy,
.rp-line-copy:focus-visible {
  opacity: 1;
}
.rp-line-copy:hover {
  color: var(--accent);
}

/* 自动换行关闭：单行不折行 + 容器横向滚动（保留横向滚动能力） */
.rp-lines.nowrap {
  overflow-x: auto;
}
.rp-lines.nowrap .rp-line {
  white-space: pre;
  word-break: normal;
}

/* 空折叠列占位：与树视图（箭头专列）同宽，Body/原始 切换时代码与行号不横跳 */
.rp-line::before {
  content: '';
  flex-shrink: 0;
  width: var(--code-fold-w);
}

.rp-line-gutter {
  flex-shrink: 0;
  /* 与请求编辑器共用 --code-gutter-* 几何（style.css 单源），代码左缘绝对对齐 */
  width: var(--code-gutter-w);
  padding-right: var(--code-gutter-gap);
  text-align: right;
  /* user-select:none 只挡住「从行号起选」这一种路径；从正文往左拖、或
   * 三击/全选时，浏览器仍会把跨过的行号一起涂蓝（正文与行号同处一个
   * 选择流，不同于 CodeMirror 把 gutter 放在独立 DOM 层）。
   * 故再抹掉行号自身的选区着色，使复制观感与请求编辑器一致。 */
  user-select: none;
  color: var(--tok-gutter);
  font-size: var(--fs-xxs);
}
.rp-line-gutter::selection {
  /* 行号被扫过时不显示高亮：选区视觉上只在正文上 */
  background-color: transparent;
  color: var(--tok-gutter);
}

.rp-line-text {
  min-width: 0;
  flex: 1;
}

.rp-frame {
  display: block;
  width: 100%;
  height: 100%;
  border: none;
  background: var(--bg-panel);
}

.rp-preview-img {
  object-fit: contain;
  padding: 8px;
}

.rp-preview-note {
  margin: 0;
  padding: 14px 16px;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.rp-empty {
  margin: 0;
  padding: 14px 16px;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.rp-note {
  margin: 0;
  padding: 6px 12px 0;
  font-size: var(--fs-xs);
  color: var(--warning);
}

.rp-more {
  display: block;
  width: 100%;
  padding: 8px;
  border: none;
  border-top: 1px dashed var(--border);
  background: none;
  font-family: inherit;
  font-size: var(--fs-xs);
  color: var(--accent);
  cursor: pointer;
}
.rp-more:hover {
  opacity: 0.8;
}

/* ---- Headers ---- */
.rp-header-row {
  display: grid;
  grid-template-columns: minmax(120px, 260px) 1fr;
  gap: 10px;
  align-items: baseline;
  padding: 5px 12px;
  border-bottom: 1px dashed var(--border);
  font-size: var(--fs-xs);
}
.rp-header-row:last-child {
  border-bottom: none;
}

.rp-header-key {
  font-weight: 600;
  color: var(--text-1);
  word-break: break-all;
  overflow-wrap: anywhere;
}

.rp-header-val {
  color: var(--text-2);
  word-break: break-all;
  overflow-wrap: anywhere;
}

/* ---- 请求（实际发出形态，只读） ---- */
.rp-req-line {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding: 2px 12px 8px;
  border-bottom: 1px dashed var(--border);
}

.rp-req-url {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  color: var(--text-1);
  word-break: break-all;
  overflow-wrap: anywhere;
}

.rp-req-template {
  margin: 0;
  padding: 6px 12px 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
  word-break: break-all;
  overflow-wrap: anywhere;
}

.rp-req-template-val {
  font-family: var(--font-mono);
  color: var(--text-2);
}

.rp-section {
  display: flex;
  align-items: baseline;
  gap: 6px;
  padding: 10px 12px 2px;
  font-size: var(--fs-xxs);
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-3);
}

.rp-section-count {
  font-weight: 600;
  color: var(--text-3);
}

.rp-section-hint {
  font-weight: 400;
  letter-spacing: 0;
  text-transform: none;
}

.rp-req-body {
  margin: 4px 12px 8px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  line-height: 1.55;
  color: var(--text-2);
  white-space: pre-wrap;
  word-break: break-all;
  max-height: 320px;
  overflow: auto;
}

/* ---- Cookies ---- */
.rp-cookie {
  margin: 0 12px 8px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.rp-cookie-top {
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
}

.rp-cookie-name {
  flex-shrink: 0;
  font-weight: 700;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  color: var(--text-1);
}

.rp-cookie-value {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  color: var(--text-2);
  word-break: break-all;
}

.rp-cookie-flags {
  flex-shrink: 0;
  display: inline-flex;
  gap: 4px;
}

.rp-flag {
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--info);
  background: var(--info-tint, var(--accent-tint));
}

.rp-cookie-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 14px;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

/* ---- 脚本运行摘要（pre/post 断言 + console 输出） ---- */
.script-card {
  padding: 10px 12px;
  border-bottom: 1px solid var(--border);
}

.script-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.script-phase {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-2);
}

.script-count {
  font-size: var(--fs-xxs);
  color: var(--success);
}

.script-count-fail {
  color: var(--danger);
}

.script-error {
  margin: 6px 0 0;
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--danger);
  white-space: pre-wrap;
  word-break: break-all;
}

.script-tests {
  margin: 8px 0 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.script-test {
  display: flex;
  align-items: baseline;
  gap: 6px;
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--text-1);
  min-width: 0;
}

.script-dot {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--success);
}

.script-test.fail .script-dot {
  background: var(--danger);
}

.script-test-name {
  word-break: break-all;
}

.script-test-err {
  color: var(--text-3);
  word-break: break-all;
}

.script-logs {
  margin: 8px 0 0;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-code);
  color: var(--text-2);
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-all;
}
</style>
