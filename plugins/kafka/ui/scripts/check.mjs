/**
 * Kafka 插件产物与清单的基础校验。
 *
 * 不替代 Rust 的 manifest 严格解析；这里检查仓库内这份清单和单文件 UI 的
 * 交付约束，避免构建后忘记更新入口或把外链资源带进沙箱 iframe。
 */
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const pluginDir = path.resolve(here, '../..')
const manifestPath = path.join(pluginDir, 'manifest.json')
const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'))
const failures = []
const check = (condition, message) => {
  if (!condition) failures.push(message)
}

check(manifest.id === 'com.miyo.kafka', 'manifest.id 必须是 com.miyo.kafka')
check(manifest.kind === 'ui-sidecar', 'Kafka 插件必须使用 ui-sidecar 形态')
check(manifest.entry === 'index.html', '入口必须是根目录 index.html')
check(manifest.sdk_version === 1, 'sdk_version 必须为 1')
check(
  manifest.sidecar?.executable === 'bin/kafka-sidecar',
  'sidecar.executable 必须是包内 bin/kafka-sidecar',
)
check(manifest.sidecar?.protocol === 1, 'sidecar.protocol 必须为 1')
check(manifest.sidecar?.restart_policy === 'on-crash', 'sidecar 崩溃重启策略必须为 on-crash')
check(
  Array.isArray(manifest.nav) && manifest.nav.length === 1,
  '必须且只注册一个 Kafka 导航入口',
)
check(
  manifest.nav?.[0]?.route === '/p/com-miyo-kafka',
  '导航路由必须是 /p/com-miyo-kafka',
)
check(
  Array.isArray(manifest.permissions) &&
    ['std.storage', 'std.events', 'runtime.process.start', 'runtime.process.stop'].every((p) =>
      manifest.permissions.includes(p),
    ),
  '必须声明 std.storage / std.events / runtime.process.start / runtime.process.stop 权限',
)

const entryPath = path.join(pluginDir, manifest.entry)
check(fs.existsSync(entryPath), '缺少构建产物 index.html')
if (fs.existsSync(entryPath)) {
  const html = fs.readFileSync(entryPath, 'utf8')
  const bytes = Buffer.byteLength(html, 'utf8')
  check(bytes < 5 * 1024 * 1024, `入口超过 5 MiB：${bytes} 字节`)
  check(!/<script[^>]+\bsrc=/i.test(html), '入口仍引用外部脚本')
  check(!/<link[^>]+rel=["']stylesheet["']/i.test(html), '入口仍引用外部样式')
  check(!/assets\//.test(html), '入口仍包含 assets/ 资源引用')
  for (const label of [
    'Kafka 集群',
    'Topic 管理',
    '消息生产',
    '消息消费',
    'Consumer Groups',
    '插件设置',
    'Sidecar 通信自检',
    '新建连接',
    'Broker 信息',
    '创建 Topic',
    'Partition / Replica / ISR',
    '管理操作已锁定',
    '发送前最终消息结构',
    '格式化 JSON',
    '连续发送',
    '调试消费者设置',
    'Offset 提交策略',
    '开始消费',
    '停止消费',
    '导出 JSON',
    '导出 CSV',
    '只读查询',
    '成员与分配 Partition',
    'Partition Offset · LEO · Lag',
    '合计 Consumer Lag',
    '刷新列表',
    '调试工作台',
    'Kafka 调试工作台',
    '已打开 Topic',
    '筛选 Topic',
    '筛选 Group',
    '打开快速跳转',
    '键盘快捷键',
    '放大阅读',
    '退出放大',
    '打开消费工作台',
    '当前集群',
  ]) {
    check(html.includes(label), `入口缺少页面：${label}`)
  }
}

if (failures.length > 0) {
  console.error('Kafka 插件校验失败：')
  for (const failure of failures) console.error(`- ${failure}`)
  process.exit(1)
}
console.log(
  `Kafka 插件校验通过：${manifest.id} v${manifest.version}，${path.basename(entryPath)} ${(fs.statSync(entryPath).size / 1024).toFixed(1)} KiB`,
)
