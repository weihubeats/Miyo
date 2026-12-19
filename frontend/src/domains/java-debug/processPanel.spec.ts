/**
 * JavaProcessPanel 单测。
 *
 * 背景（真实反馈，2026-11）：点了「断开 agent」，左侧进程列表仍显示「已连接」。
 * 根因是面板只读扫描结果里的 `p.attached`——那是后端进程扫描快照，
 * 断开后要等下一轮轮询才变（自动刷新关闭时永远不变），而 `attachedPids`
 * 直接来自会话表、`detach()` 一返回就更新。这里锁定「会话列表优先」。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import JavaProcessPanel from './components/JavaProcessPanel.vue'
import { useLocaleStore } from '@/stores/locale'
import type { JavaProcessInfo, JavaProcessListSummary } from '@/types/miyoApi'

function proc(overrides: Partial<JavaProcessInfo> = {}): JavaProcessInfo {
  return {
    pid: 70513,
    main_class: 'com.redotpay.PayApplication',
    display_name: 'com.redotpay.PayApplication',
    command_line: 'java com.redotpay.PayApplication',
    java_executable: '/jdk/bin/java',
    java_home: '/jdk',
    java_version: '17.0.16',
    jvm_vendor: 'Azul',
    kind: 'jdk',
    started_at: '',
    elapsed: '19:16',
    uid: '501',
    attachable: true,
    attach_block_reason: null,
    attached: false,
    source: 'os_scan',
    ...overrides,
  }
}

const summary: JavaProcessListSummary = {
  processes: [],
  toolchain_count: 1,
  launcher_ready: true,
  agent_ready: true,
  scan_ms: 3,
  hints: [],
}

function mountPanel(overrides: Record<string, unknown> = {}) {
  return mount(JavaProcessPanel, {
    props: {
      summary,
      processes: [proc()],
      loading: false,
      search: '',
      activePid: null,
      attachedPids: [],
      autoRefresh: false,
      componentsDownloading: false,
      ...overrides,
    },
  })
}

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  vi.clearAllMocks()
})

describe('JavaProcessPanel 已连接状态', () => {
  it('会话表里有该 pid → 立即显示「已连接」（不依赖扫描快照）', () => {
    const wrapper = mountPanel({
      processes: [proc({ attached: false })],
      attachedPids: [70513],
    })
    expect(wrapper.text()).toContain('已连接')
    // 已连接时不显示「连接」按钮
    expect(wrapper.find('[data-testid="java-attach-btn"]').exists()).toBe(false)
  })

  it('扫描快照仍说 attached=true 但会话表已空 → 以会话表为准，显示可连接', () => {
    // 断开瞬间的典型状态：detach 已返回（会话移除），扫描结果还没刷新
    const wrapper = mountPanel({
      processes: [proc({ attached: true })],
      attachedPids: [],
    })
    expect(wrapper.text()).not.toContain('已连接')
    expect(wrapper.find('[data-testid="java-attach-btn"]').exists()).toBe(true)
  })

  it('扫描快照 attached=true 且会话表有 → 仍为已连接（兜底不倒退）', () => {
    const wrapper = mountPanel({
      processes: [proc({ attached: true })],
      attachedPids: [70513],
    })
    expect(wrapper.text()).toContain('已连接')
  })

  it('从未连接 → 显示可连接 + 连接按钮', () => {
    const wrapper = mountPanel({ attachedPids: [] })
    expect(wrapper.find('[data-testid="java-attach-btn"]').exists()).toBe(true)
  })
})

describe('JavaProcessPanel 进程发现信息展示', () => {
  it('展示进程名 / PID / Java 版本 / JVM 参数摘要 / 主类 / 工作目录 / 启动时间 / Attach 支持', () => {
    const wrapper = mountPanel({
      processes: [
        proc({
          jvm_args_summary: '-Xmx512m -Dspring.profiles.active=dev',
          working_dir: '/srv/order-service',
          started_at: 'Tue Dec 15 10:00:00 2026',
        }),
      ],
    })
    const text = wrapper.text()
    expect(text).toContain('com.redotpay.PayApplication')
    expect(wrapper.get('[data-testid="java-process-pid"]').text()).toContain('70513')
    expect(wrapper.get('[data-testid="java-process-java"]').text()).toContain('17.0.16')
    expect(wrapper.get('[data-testid="java-process-jvm-args"]').text()).toContain(
      '-Xmx512m -Dspring.profiles.active=dev',
    )
    expect(wrapper.get('[data-testid="java-process-main-class"]').text()).toContain(
      'com.redotpay.PayApplication',
    )
    expect(wrapper.get('[data-testid="java-process-workdir"]').text()).toContain(
      '/srv/order-service',
    )
    expect(wrapper.get('[data-testid="java-process-started"]').text()).toContain(
      'Tue Dec 15 10:00:00 2026',
    )
    expect(text).toContain('支持 Attach')
  })

  it('旧后端缺 jvm_args_summary / working_dir 时：参数从命令行派生，工作目录显示未获取', () => {
    const wrapper = mountPanel({
      processes: [
        proc({
          jvm_args_summary: undefined,
          working_dir: undefined,
          command_line: '/jdk/bin/java -Xms64m -jar /opt/app.jar',
        }),
      ],
    })
    expect(wrapper.get('[data-testid="java-process-jvm-args"]').text()).toContain('-Xms64m')
    expect(wrapper.get('[data-testid="java-process-workdir"]').text()).toContain('未获取')
  })

  it('标注可能属于当前项目的进程与最近连接进程', () => {
    const wrapper = mountPanel({
      processes: [proc({ pid: 111 }), proc({ pid: 222, display_name: 'Other' })],
      likelyProjectPids: [111],
      recentPid: 222,
    })
    expect(wrapper.get('[data-testid="java-process-111"]').text()).toContain('可能是当前项目')
    expect(wrapper.get('[data-testid="java-process-111"]').find('[data-testid="java-process-recent"]').exists()).toBe(false)
    expect(wrapper.get('[data-testid="java-process-222"]').text()).toContain('最近连接')
  })

  it('不可 Attach 的进程展示分类后的明确原因（权限不足），而非通用失败', () => {
    const wrapper = mountPanel({
      processes: [
        proc({
          attachable: false,
          attach_block_reason: '进程属于其他用户（uid 0），当前用户（uid 501）无权 attach',
        }),
      ],
    })
    const block = wrapper.get('[data-testid="java-process-block-reason"]').text()
    expect(block).toContain('用户权限不足')
    expect(block).toContain('当前用户无权 Attach')
    expect(wrapper.find('[data-testid="java-attach-btn"]').exists()).toBe(false)
  })

  it('扫描失败时展示错误提示', () => {
    const wrapper = mountPanel({ scanError: 'plugin disabled' })
    expect(wrapper.get('[data-testid="java-process-scan-error"]').text()).toContain('plugin disabled')
  })

  it('未连接显示「端口 连接后分配」，已连接显示会话端口', () => {
    const idle = mountPanel()
    expect(idle.get('[data-testid="java-process-port"]').text()).toContain('连接后分配')

    const attached = mountPanel({
      attachedPids: [70513],
      sessionPorts: { 70513: 49_152 },
    })
    expect(attached.get('[data-testid="java-process-port"]').text()).toContain('49152')
  })

  it('会话存在但旧后端不带端口时不显示伪端口', () => {
    const wrapper = mountPanel({ attachedPids: [70513], sessionPorts: { 70513: null } })
    expect(wrapper.get('[data-testid="java-process-port"]').text()).not.toContain('49152')
    expect(wrapper.get('[data-testid="java-process-port"]').text()).toContain('已就绪')
  })
})