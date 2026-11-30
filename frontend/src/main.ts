/**
 * 应用入口：装配 Pinia（状态）+ Router（视图路由）。
 * 全局 Toast / Progress 由 App.vue 挂载一次，勿在视图内重复实例化。
 */
import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from '@/App.vue'
import router from '@/router'
import { useThemeStore } from '@/stores/theme'
import { useLocaleStore } from '@/stores/locale'
import { usePluginManager } from '@/plugins/manager'
import { migrateLegacyStorageKeys } from '@/utils/legacyStorage'
// 字体：仅 latin 子集 + 仅 woff2 + 400/500/700（原 8 个 fontsource 入口产出
// 44 个 woff/woff2 共 760KB，占 dist 约 1/3），声明见 fonts.css。
import './fonts.css'
import './style.css'
import tooltipOverflow from '@/directives/tooltipOverflow'
import focusEnd from '@/directives/focusEnd'

// macOS 无边框标题栏（Overlay）：标记平台，供全局 CSS 为顶部栏预留交通灯空间。
if (navigator.userAgent.includes('Mac')) {
  document.documentElement.setAttribute('data-platform', 'macos')
}

// 窗口标记：只有主窗（label 'main'）是 Overlay 标题栏、交通灯压在 Web 内容
// 左上角；实时调试 popout 等弹出子窗用原生标题栏，无需预留。label 与官方
// getCurrentWindow() 同源（__TAURI_INTERNALS__.metadata.currentWindow.label），
// 同步读避免首帧闪烁；浏览器预览无此内部对象，不设置。
const windowLabel = (
  window as unknown as {
    __TAURI_INTERNALS__?: { metadata?: { currentWindow?: { label?: string } } }
  }
).__TAURI_INTERNALS__?.metadata?.currentWindow?.label
if (windowLabel) {
  document.documentElement.setAttribute('data-window', windowLabel)
}

const pinia = createPinia()

// 品牌更名（RustFox → Miyo）的 localStorage 旧键迁移：必须先于任何读偏好键的
// store 初始化（主题 / 语言），否则老用户升级后偏好回落默认值。
migrateLegacyStorageKeys()

// 防闪烁（FOUC）：主题同步生效；语言字典按需（en 动态 import），在挂载前补齐。
useThemeStore(pinia).init()
void bootstrap()

async function bootstrap(): Promise<void> {
  const boot = bootBridge()
  try {
    // 等启动语言字典就绪再挂载：首帧即完整文案，不回落另一语言。
    // （模块顶层 await 会撞 es2020 构建目标，故放这里。）
    await useLocaleStore(pinia).init()
    // 插件系统引导：拉取已安装插件并激活启用项（异步，不阻塞首屏挂载；
    // 激活完成前导航区不含插件项——按需加载，未启用插件零字节拉取）。
    void usePluginManager(pinia).boot()
    // 首屏视图先显式预取：懒加载 chunk 加载失败 / 模块顶层抛错时，错误会落进
    // 首屏自检（→ 重载一次 → 可见的诊断卡片），而不是「Vue 挂载成功、路由永远
    // 解析不出组件」——那种情况页面只剩左上角品牌角标，用户看到的就是一片黑
    // （issue #192 Windows Server 2016 实测）。预取成功后路由 import 命中同一
    // 模块，无额外开销。
    try {
      await preloadFirstView()
    } catch (err) {
      failFirstView(err)
      return
    }
    createApp(App)
      .use(pinia)
      .use(router)
      .directive('tooltip-overflow', tooltipOverflow)
      .directive('focus-end', focusEnd)
      .mount('#app')
    boot?.done?.()
    reportFrontendReady()
    startRenderHeartbeat()
    watchFirstView(router)
  } catch (err) {
    console.error('[miyo.bootstrap]', err)
    boot?.fail?.(err)
  }
}

/** 首屏视图（`router/index.ts` 的 `/` → `/projects`）与超时阈值。 */
const FIRST_VIEW_LOADER = () => import('@/domains/workspace/views/ProjectList.vue')
const FIRST_VIEW_TIMEOUT_MS = 4000
/** 首屏失败只自动重载一次（sessionStorage 标记，成功渲染后清除）。 */
const FIRST_VIEW_RETRY_KEY = 'miyo.retry.first-view'

/**
 * `index.html` 内联脚本暴露的启动兜底桥（ES5 写，无框架依赖）。
 *
 * 三个入口：`done` 挂载成功交棒、`fail` 挂载前故障、`reportStartupFailure`
 * 挂载后首屏视图没渲染出来（盖诊断卡片 + 上报壳侧）。
 */
type BootBridge = {
  done?: () => void
  fail?: (err: unknown) => void
  reportStartupFailure?: (reason: string) => void
}

function bootBridge(): BootBridge {
  return (window as unknown as { __MIYO_BOOT__?: BootBridge }).__MIYO_BOOT__ ?? {}
}

/** 预取首屏视图：把「chunk 加载失败」提前到挂载前，交给兜底卡片显示。 */
async function preloadFirstView(): Promise<unknown> {
  try {
    return await FIRST_VIEW_LOADER()
  } catch {
    // 一次原样重试：WebView2 上 chunk 请求偶发失败（磁盘/安全软件拦截子资源、
    // 自定义协议栈抖动），失败记录通常不会长期驻留，间隔一小段再取往往就成功。
    await new Promise((resolve) => setTimeout(resolve, 300))
    return FIRST_VIEW_LOADER()
  }
}

/**
 * 首屏渲染自检（issue #192 第三轮）。
 *
 * 用户实测的故障形态：窗口正常、`frontend ready` 准时到达、rAF 心跳照常，
 * 但只有左上角品牌角标可见——`App.vue` 只在 `route.matched.length === 0` 时
 * 渲染那个角标，说明 Vue 挂载成功而**路由首屏组件从未解析出来**。页面本来
 * 就没有内容可画，任何「画面冻结」类兜底都不可能命中，只能在这里收口：
 *
 * 1. 路由报错 / 超时未解析 → 自动重载一次（chunk 请求偶发失败时重载即恢复）；
 * 2. 仍失败 → 交给 `index.html` 盖诊断卡片，并把原因送壳侧写日志 + 弹原生框。
 */
function watchFirstView(r: typeof router): void {
  let timer: number | undefined
  const settle = (): void => {
    if (timer !== undefined) window.clearTimeout(timer)
    timer = undefined
    clearFirstViewRetry()
  }
  r.afterEach(() => {
    if (r.currentRoute.value.matched.length > 0) settle()
  })
  r.onError((err) => {
    // 已经有界面时（运行期某次导航失败）不覆盖用户视图，只记日志。
    if (r.currentRoute.value.matched.length > 0) {
      console.error('[miyo.router] navigation failed', err)
      return
    }
    failFirstView(err)
  })
  timer = window.setTimeout(() => {
    if (r.currentRoute.value.matched.length > 0) return
    failFirstView(
      new Error(`first view route unresolved (path=${r.currentRoute.value.fullPath})`),
    )
  }, FIRST_VIEW_TIMEOUT_MS)
  if (r.currentRoute.value.matched.length > 0) settle()
}

/** 首屏失败：先重载一次，再落诊断（卡片 + 壳侧日志 + 原生框）。 */
function failFirstView(err: unknown): void {
  const reason = err instanceof Error ? `${err.name}: ${err.message}` : String(err)
  console.error('[miyo.startup] first view failed', err)
  // 交棒给「挂载后」兜底：停掉 index.html 的 10 秒启动计时，避免两层兜底叠卡片。
  bootBridge().done?.()
  if (retryFirstViewOnce()) return
  bootBridge().reportStartupFailure?.(reason)
}

/**
 * 首屏失败时自动重载一次。
 *
 * WebView2 的 chunk 请求偶发失败（旧系统 / 虚拟机 / 安全软件拦截子资源）时，
 * 重载一次往往就能恢复；sessionStorage 标记保证不会循环重载。
 */
function retryFirstViewOnce(): boolean {
  try {
    if (sessionStorage.getItem(FIRST_VIEW_RETRY_KEY)) return false
    sessionStorage.setItem(FIRST_VIEW_RETRY_KEY, '1')
    window.location.reload()
    return true
  } catch {
    // 存储不可用：不重载，直接走诊断
    return false
  }
}

/** 首屏渲染成功后清除重试标记：下次真出问题还能再救一次。 */
function clearFirstViewRetry(): void {
  try {
    sessionStorage.removeItem(FIRST_VIEW_RETRY_KEY)
  } catch {
    // 存储不可用：忽略
  }
}

/**
 * 告知壳层「界面已真正挂载」：壳侧首帧看门狗超过 8 秒收不到这个事件就当黑屏，
 * 弹原生框给出 WebView2 / 硬件加速 / 日志路径三条指引（前端黑屏时用户点不到设置）。
 * 事件名与 `frontend/src-tauri/src/main.rs` 的常量保持一致；浏览器预览无 IPC 时静默跳过。
 */
function reportFrontendReady(): void {
  const internals = (
    window as unknown as {
      __TAURI_INTERNALS__?: { invoke?: (cmd: string, args?: unknown) => Promise<unknown> }
    }
  ).__TAURI_INTERNALS__
  if (!internals?.invoke) return
  void internals.invoke('plugin:event|emit', { event: 'miyo:frontend-ready', payload: null }).catch(() => {
    // 壳层未注册监听（旧版后端 / 纯前端调试）：不影响启动
  })
}

/**
 * 渲染心跳：`requestAnimationFrame` 每跑一帧就通知壳层一次（节流到约 1 秒）。
 *
 * 壳侧（`frontend/src-tauri/src/shell_guard.rs`）据此判断画面是否还在刷新。
 * 存在的意义：有些环境下页面加载成功、`frontend-ready` 准时到达，但
 * 合成器输出永不呈现到窗口——用户看到的是全黑，而「就绪」信号无法区分。
 * rAF 停止 = 帧不再被提交 = 画面冻结，这是唯一可靠的判断依据。
 *
 * 浏览器预览无 IPC 时静默跳过；`prefers-reduced-motion` 下 rAF 仍在跑，不受影响。
 */
function startRenderHeartbeat(): void {
  const internals = (
    window as unknown as {
      __TAURI_INTERNALS__?: { invoke?: (cmd: string, args?: unknown) => Promise<unknown> }
    }
  ).__TAURI_INTERNALS__
  if (!internals?.invoke) return
  const send = internals.invoke
  let last = 0
  const tick = (now: number): void => {
    if (now - last >= HEARTBEAT_INTERVAL_MS) {
      last = now
      // 不等结果、不处理错误：心跳丢失本身由壳侧超时判定，这里重试无意义。
      // 必须带插件命名空间：miyo 的所有命令都注册在插件 invoke_handler 里
      // （`plugin:miyo|render_heartbeat`）。裸命令名会被壳侧判为未知命令而拒绝，
      // 心跳计数恒为 0 —— 渲染守卫随即误判「画面冻结」并弹窗（v0.0.68 实测）。
      void send('plugin:miyo|render_heartbeat').catch(() => {})
    }
    requestAnimationFrame(tick)
  }
  requestAnimationFrame(tick)
}

/** 心跳节流间隔：壳侧看门狗按秒级判定停滞，1 秒一次足够且开销可忽略。 */
const HEARTBEAT_INTERVAL_MS = 1000
