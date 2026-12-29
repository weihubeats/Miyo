/**
 * XXL-JOB 插件产物与清单的基础校验。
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

check(manifest.id === 'com.miyo.xxl-job', 'manifest.id 必须是 com.miyo.xxl-job')
check(manifest.kind === 'ui-sidecar', 'XXL-JOB 插件必须使用 ui-sidecar 形态')
check(manifest.entry === 'index.html', '入口必须是根目录 index.html')
check(manifest.sdk_version === 1, 'sdk_version 必须为 1')
check(
  manifest.sidecar?.executable === 'bin/xxl-job-sidecar',
  'sidecar.executable 必须是包内 bin/xxl-job-sidecar',
)
check(manifest.sidecar?.protocol === 1, 'sidecar.protocol 必须为 1')
check(manifest.sidecar?.restart_policy === 'on-crash', 'sidecar 崩溃重启策略必须为 on-crash')
check(
  Array.isArray(manifest.nav) && manifest.nav.length === 1,
  '必须且只注册一个 XXL-JOB 导航入口',
)
check(
  manifest.nav?.[0]?.route === '/p/com-miyo-xxl-job',
  '导航路由必须是 /p/com-miyo-xxl-job',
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
    'XXL-JOB 管理工作台',
    'Admin 实例',
    '新增实例',
    '测试连接',
    '调度总览',
    'Sidecar 状态',
    '重新启动 Sidecar',
    '私有存储自检',
    '健康检查',
    '加载中',
    '暂无数据',
  ]) {
    check(html.includes(label), `入口缺少页面：${label}`)
  }
}

if (failures.length > 0) {
  console.error('XXL-JOB 插件校验失败：')
  for (const failure of failures) console.error(`- ${failure}`)
  process.exit(1)
}
console.log('XXL-JOB 插件校验通过')
