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
    '只读模式',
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
    'Consumer Groups 列表',
    '模糊搜索 Group ID',
    '订阅 Topic',
    '成员列表 · Partition Assignment',
    'Partition 消费进度 · Committed Offset · Log End Offset · Lag',
    '返回 Group 列表',
    '复制 Group ID',
    '刷新当前页概览',
    '渐进加载全部概览以全局排序',
    '调试工作台',
    'Kafka 调试工作台',
    'Consumer Lag Top N',
    '加载 Lag 排行',
    '集群健康',
    '快速开始',
    'Sidecar 进程',
    'Broker 列表',
    '最近消息发送',
    '最近消费任务',
    'Topic 列表',
    'Topic 名称',
    'Partition 数量',
    '自定义配置数量',
    '收藏筛选',
    '消息查询',
    '筛选 Topic',
    '筛选 Group',
    '打开快速跳转',
    '键盘快捷键',
    '放大阅读',
    '退出放大',
    '打开消费工作台',
    '当前集群',
    '暂无历史采样数据',
    'Total Lag 历史曲线',
    '关注并采样此 Group',
    '批量导入与发送',
    '导入 JSON / CSV 文件',
    '从当前表单添加',
    '开始批量发送',
    '停止批量发送',
    '重发失败 / 超时',
    '速率限制（条/秒，0 = 不限）',
    '超时不确定',
    '批量发送结果',
    '模板目录',
    '最近使用',
    '发送超时仅表示本地等待 Broker 确认结束',
    '对比所选消息',
    '消息对比',
    'JSON 结构化 Diff',
    '文本 Diff',
    '复制到 Producer 编辑器',
    '消息回放',
    '消息回放确认（重新生产，不修改原消息）',
    '确认回放并发送',
    '目标 Topic（默认留空，不发送回原 Topic）',
    '发送前完整预览',
    '回放记录',
    '配置名称',
    '当前生效值',
    '修改权限',
    '全部配置',
    '搜索配置名称或值',
    '变更预览（原值 → 新值）',
    '部分修改失败',
    '配置验证失败',
    '无权限修改',
    'Partition 详情',
    'Leader Broker',
    'Replica 数量',
    'ISR 数量',
    '无 Leader',
    'ISR 不完整',
    'Replica 数量不一致',
    '元数据异常',
    'Leader 不存在',
    'ISR 少于 Replica',
    '元数据查询失败',
    '查询该 Partition 消息',
    '正在分批加载概览',
    '重试失败项',
    '部分 Group 查询失败',
    '重试列表',
    '查看 Group 详情',
    '本 Topic 消费进度',
    'Offset 详情',
    '按 Committed Offset 查询消息',
    'Partition / Offset 快速定位',
    '格式化 JSON：开',
    '复制消息 JSON',
    '查看 Partition 消费进度',
    '跳转 Group 详情',
    '排障',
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
