import assert from 'node:assert/strict'
import test from 'node:test'
import {
  CONFIG_FILTERS,
  KAFKA_CONFIG_DOCS,
  buildConfigDiffRows,
  buildTopicConfigRows,
  classifyTopicConfigUpdateError,
  classifyTopicConfigUpdateResult,
  collectDiffRiskWarnings,
  configDocFor,
  configRiskWarnings,
  countConfigsByFilter,
  matchesConfigQuery,
} from './topicConfigs.ts'
import type { TopicConfigItem, TopicConfigUpdateResult } from './topics.ts'

function config(overrides: Partial<TopicConfigItem> & { name: string }): TopicConfigItem {
  return {
    value: null,
    source: 'DEFAULT',
    is_read_only: false,
    is_default: true,
    is_sensitive: false,
    ...overrides,
  }
}

const REQUIRED_DOCS = [
  'retention.ms',
  'retention.bytes',
  'cleanup.policy',
  'compression.type',
  'min.insync.replicas',
  'segment.bytes',
  'max.message.bytes',
  'delete.retention.ms',
]

test('过滤项覆盖全部、动态覆盖、Broker 默认/动态、只读、可修改、敏感', () => {
  const labels = CONFIG_FILTERS.map((item) => item.label)
  assert.deepEqual(labels, [
    '全部配置',
    'Topic 动态覆盖',
    'Broker 默认',
    'Broker 动态配置',
    '只读',
    '可修改',
    '敏感配置',
  ])
  const configs: TopicConfigItem[] = [
    config({ name: 'retention.ms', value: '120000', source: 'DYNAMIC_TOPIC', is_default: false }),
    config({ name: 'cleanup.policy', value: 'delete', source: 'DEFAULT' }),
    config({ name: 'segment.bytes', value: '1073741824', source: 'STATIC_BROKER' }),
    config({ name: 'max.message.bytes', value: '1048588', source: 'DYNAMIC_BROKER', is_default: false }),
    config({ name: 'compression.type', value: 'producer', source: 'DYNAMIC_DEFAULT_BROKER', is_default: false }),
    config({ name: 'min.insync.replicas', value: '1', source: 'DEFAULT', is_read_only: true }),
    config({ name: 'secret.config', value: null, source: 'DYNAMIC_TOPIC', is_sensitive: true }),
  ]
  const names = (filter: Parameters<typeof buildTopicConfigRows>[1]) =>
    buildTopicConfigRows(configs, filter).map((row) => row.name).sort()
  assert.equal(names('all').length, 7)
  assert.deepEqual(names('dynamic_topic'), ['retention.ms', 'secret.config'])
  assert.deepEqual(names('broker_default'), ['cleanup.policy', 'min.insync.replicas', 'segment.bytes'])
  assert.deepEqual(names('broker_dynamic'), ['compression.type', 'max.message.bytes'])
  assert.deepEqual(names('read_only'), ['min.insync.replicas'])
  assert.ok(names('editable').includes('retention.ms'))
  assert.ok(!names('editable').includes('min.insync.replicas'))
  assert.ok(!names('editable').includes('secret.config'))
  assert.deepEqual(names('sensitive'), ['secret.config'])
  assert.deepEqual(countConfigsByFilter(configs), {
    all: 7,
    dynamic_topic: 2,
    broker_default: 3,
    broker_dynamic: 2,
    read_only: 1,
    editable: 5,
    sensitive: 1,
  })
})

test('组合搜索匹配配置名称与真实值，不匹配说明文案或隐藏敏感值', () => {
  const item = config({
    name: 'retention.ms',
    value: '604800000',
    source: 'DYNAMIC_TOPIC',
    is_default: false,
  })
  assert.equal(matchesConfigQuery(item, 'retention'), true)
  assert.equal(matchesConfigQuery(item, '604800000'), true)
  assert.equal(matchesConfigQuery(item, 'retention 604800000'), true)
  assert.equal(matchesConfigQuery(item, 'retention 999'), false)
  assert.equal(matchesConfigQuery(item, '消息保留时间'), false)

  const sensitive = config({
    name: 'secret.config',
    value: null,
    source: 'DYNAMIC_TOPIC',
    is_sensitive: true,
  })
  assert.equal(matchesConfigQuery(sensitive, 'secret'), true)
  assert.equal(matchesConfigQuery(sensitive, 'super-secret'), false)

  const configs: TopicConfigItem[] = [item, sensitive]
  const rows = buildTopicConfigRows(configs, 'dynamic_topic', '604800000')
  assert.deepEqual(rows.map((row) => row.name), ['retention.ms'])
})

test('常见 Kafka 配置提供中文说明 Tooltip，且说明与真实值分离', () => {
  for (const key of REQUIRED_DOCS) {
    const doc = configDocFor(key)
    assert.ok(doc, `缺少 ${key} 配置说明`)
    assert.ok(doc.summary.length > 8)
    assert.match(doc.summary, /[\u4e00-\u9fff]/)
  }
  assert.equal(configDocFor('not.a.real.config'), null)

  const item = config({
    name: 'retention.ms',
    value: '604800000',
    source: 'DYNAMIC_TOPIC',
    is_default: false,
  })
  const [row] = buildTopicConfigRows([item])
  assert.equal(row.value, '604800000')
  assert.equal(row.valueDisplay, '604800000')
  assert.notEqual(row.valueDisplay, row.doc?.summary)
  assert.equal(row.doc, KAFKA_CONFIG_DOCS['retention.ms'])
})

test('配置行展示来源、权限、敏感隐藏与长值完整保留', () => {
  const longValue = 'x'.repeat(500)
  const rows = buildTopicConfigRows([
    config({
      name: 'max.message.bytes',
      value: longValue,
      source: 'DYNAMIC_TOPIC',
      is_default: false,
    }),
    config({
      name: 'secret.config',
      value: 'should-not-leak',
      source: 'DYNAMIC_TOPIC',
      is_default: false,
      is_sensitive: true,
    }),
    config({ name: 'min.insync.replicas', value: '1', source: 'DEFAULT', is_read_only: true }),
    config({ name: 'cleanup.policy', value: null, source: 'DEFAULT' }),
  ])
  const byName = new Map(rows.map((row) => [row.name, row]))
  const longRow = byName.get('max.message.bytes')
  assert.equal(longRow?.valueDisplay, longValue)
  assert.equal(longRow?.value, longValue)
  assert.equal(longRow?.canView, true)
  assert.equal(longRow?.canCopy, true)
  assert.equal(longRow?.canReset, true)
  assert.equal(longRow?.permissionLabel, '可修改')

  const secretRow = byName.get('secret.config')
  assert.equal(secretRow?.isSensitive, true)
  assert.equal(secretRow?.value, null)
  assert.equal(secretRow?.valueDisplay, '已隐藏（敏感）')
  assert.equal(secretRow?.canView, false)
  assert.equal(secretRow?.canCopy, false)
  assert.equal(secretRow?.isEditable, false)
  assert.equal(secretRow?.canReset, false)

  const readOnlyRow = byName.get('min.insync.replicas')
  assert.equal(readOnlyRow?.isEditable, false)
  assert.equal(readOnlyRow?.permissionLabel, '只读')

  const unsetRow = byName.get('cleanup.policy')
  assert.equal(unsetRow?.isUnset, true)
  assert.equal(unsetRow?.valueDisplay, '—（未设置）')
  assert.equal(unsetRow?.canView, false)
})

test('Diff 预览显示原值 → 新值与明确的恢复默认，并给出风险提示', () => {
  const current: TopicConfigItem[] = [
    config({ name: 'retention.ms', value: '120000', source: 'DYNAMIC_TOPIC', is_default: false }),
    config({ name: 'cleanup.policy', value: 'compact', source: 'DYNAMIC_TOPIC', is_default: false }),
    config({ name: 'segment.bytes', value: '1073741824', source: 'DEFAULT' }),
    config({ name: 'max.message.bytes', value: '1048588', source: 'DEFAULT' }),
  ]
  const diff = buildConfigDiffRows(
    [
      { name: 'retention.ms', value: '300000', original: '120000', isNew: false, reset: false },
      { name: 'cleanup.policy', value: 'compact', original: 'compact', isNew: false, reset: true },
      { name: 'segment.bytes', value: '1073741824', original: '1073741824', isNew: false, reset: false },
      { name: 'max.message.bytes', value: '2097152', isNew: true, reset: false },
      { name: 'min.insync.replicas', value: '', isNew: true, reset: false },
    ],
    current,
  )
  assert.deepEqual(diff.map((row) => row.name), [
    'retention.ms',
    'cleanup.policy',
    'max.message.bytes',
  ])
  assert.equal(diff[0].originalDisplay, '120000')
  assert.equal(diff[0].newDisplay, '300000')
  assert.equal(diff[0].isReset, false)
  assert.ok(diff[0].warnings.some((warning) => warning.category === 'retention'))

  const reset = diff[1]
  assert.equal(reset.originalDisplay, 'compact')
  assert.equal(reset.newDisplay, '恢复默认（Broker 默认值）')
  assert.equal(reset.isReset, true)
  assert.ok(reset.warnings.some((warning) => warning.label === '恢复默认'))

  const added = diff[2]
  assert.equal(added.originalDisplay, '1048588')
  assert.equal(added.newDisplay, '2097152')
  assert.ok(added.warnings.some((warning) => warning.category === 'producer'))
  assert.ok(added.warnings.some((warning) => warning.category === 'consumer'))

  const allWarnings = collectDiffRiskWarnings(diff)
  assert.ok(allWarnings.length >= 3)
  // 重复风险文案去重
  assert.equal(
    new Set(allWarnings.map((warning) => `${warning.label}:${warning.text}`)).size,
    allWarnings.length,
  )
})

test('风险提示覆盖生产者、消费者、消息保留与数据安全', () => {
  const categories = new Set<string>()
  for (const key of REQUIRED_DOCS) {
    for (const warning of configRiskWarnings(key)) categories.add(warning.category)
  }
  assert.ok(categories.has('producer'))
  assert.ok(categories.has('consumer'))
  assert.ok(categories.has('retention'))
  assert.ok(categories.has('data_safety'))
  assert.ok(configRiskWarnings('min.insync.replicas').some((w) => w.level === 'danger'))
  assert.deepEqual(configRiskWarnings('not.a.real.config'), [])
})

test('修改结果区分修改成功、部分失败、配置验证失败与无权限修改', () => {
  const current: TopicConfigItem[] = [
    config({ name: 'retention.ms', value: '120000', source: 'DYNAMIC_TOPIC', is_default: false }),
    config({ name: 'cleanup.policy', value: 'compact', source: 'DYNAMIC_TOPIC', is_default: false }),
  ]
  const changes = [
    { name: 'retention.ms', value: '300000' },
    { name: 'cleanup.policy', value: null },
  ]
  const success: TopicConfigUpdateResult = {
    topic: 'orders',
    applied: ['retention.ms', 'cleanup.policy'],
    status: 'success',
    verified: true,
    results: [
      {
        name: 'retention.ms',
        status: 'applied',
        before: '120000',
        after: '300000',
        after_source: 'DYNAMIC_TOPIC',
        verified: true,
        is_sensitive: false,
      },
      {
        name: 'cleanup.policy',
        status: 'applied',
        before: 'compact',
        after: 'delete',
        after_source: 'DEFAULT',
        verified: true,
        is_sensitive: false,
      },
    ],
  }
  const successView = classifyTopicConfigUpdateResult(success, changes, current)
  assert.equal(successView.status, 'success')
  assert.equal(successView.title, '修改成功')
  assert.equal(successView.verified, true)
  assert.equal(successView.items[0].afterDisplay, '300000')
  assert.equal(successView.items[1].sourceLabel, 'Broker 默认')

  const partialView = classifyTopicConfigUpdateResult(
    {
      ...success,
      applied: ['retention.ms'],
      status: 'partial_failed',
      verified: false,
      results: [
        success.results![0],
        {
          name: 'cleanup.policy',
          status: 'failed',
          message: 'Broker 读回仍为 Topic 动态覆盖',
          before: 'compact',
          after: 'compact',
          after_source: 'DYNAMIC_TOPIC',
          verified: false,
          is_sensitive: false,
        },
      ],
    },
    changes,
    current,
  )
  assert.equal(partialView.status, 'partial_failed')
  assert.equal(partialView.title, '部分修改失败')
  assert.equal(partialView.tone, 'warn')
  assert.equal(partialView.items[1].statusLabel, '未生效')

  const validationView = classifyTopicConfigUpdateResult(
    {
      topic: 'orders',
      applied: [],
      status: 'validation_failed',
      verified: false,
      results: changes.map((change) => ({
        name: change.name,
        status: 'validation_failed',
        message: 'Invalid config',
        verified: false,
        is_sensitive: false,
      })),
    },
    changes,
    current,
  )
  assert.equal(validationView.status, 'validation_failed')
  assert.equal(validationView.title, '配置验证失败')
  assert.equal(validationView.tone, 'error')

  const permissionView = classifyTopicConfigUpdateResult(
    {
      topic: 'orders',
      applied: [],
      status: 'permission_denied',
      verified: false,
      results: changes.map((change) => ({
        name: change.name,
        status: 'permission_denied',
        message: 'Topic authorization failed',
        verified: false,
        is_sensitive: false,
      })),
    },
    changes,
    current,
  )
  assert.equal(permissionView.status, 'permission_denied')
  assert.equal(permissionView.title, '无权限修改')
  assert.equal(permissionView.tone, 'error')
})

test('请求级错误码也归类为无权限/配置验证失败，且不泄露敏感值', () => {
  const changes = [{ name: 'secret.config', value: 'new-secret' }]
  const current: TopicConfigItem[] = [
    config({
      name: 'secret.config',
      value: null,
      source: 'DYNAMIC_TOPIC',
      is_default: false,
      is_sensitive: true,
    }),
  ]
  const permission = classifyTopicConfigUpdateError(
    Object.assign(new Error('Topic authorization failed'), { code: 'PERMISSION_DENIED' }),
    changes,
    current,
  )
  assert.equal(permission.status, 'permission_denied')
  assert.equal(permission.title, '无权限修改')
  assert.equal(permission.items[0].beforeDisplay, '已隐藏（敏感）')
  assert.equal(permission.items[0].afterDisplay, '已隐藏（敏感）')

  const validation = classifyTopicConfigUpdateError(
    Object.assign(new Error('Invalid config'), { code: 'CONFIG_VALIDATION_FAILED' }),
    changes,
    current,
  )
  assert.equal(validation.status, 'validation_failed')
  assert.equal(validation.title, '配置验证失败')

  const network = classifyTopicConfigUpdateError(new Error('sidecar timeout'), changes, current)
  assert.equal(network.status, 'failed')
  assert.match(network.description, /sidecar timeout/)
})

test('31 项与更多配置项的构建性能且不重复创建说明对象', () => {
  const configs: TopicConfigItem[] = []
  for (let i = 0; i < 1000; i += 1) {
    const known = REQUIRED_DOCS[i % REQUIRED_DOCS.length]
    configs.push(
      config({
        name: i < REQUIRED_DOCS.length ? REQUIRED_DOCS[i] : `${known}.${i}`,
        value: String(i),
        source: i % 3 === 0 ? 'DYNAMIC_TOPIC' : i % 3 === 1 ? 'DEFAULT' : 'DYNAMIC_BROKER',
        is_default: i % 3 === 1,
        is_read_only: i % 7 === 0,
        is_sensitive: i % 11 === 0,
      }),
    )
  }
  const thirtyOne = configs.slice(0, 31)
  const started = performance.now()
  const rows31 = buildTopicConfigRows(thirtyOne, 'all', '')
  const rowsAll = buildTopicConfigRows(configs, 'all', '')
  const rowsFiltered = buildTopicConfigRows(configs, 'editable', 'retention 1')
  const elapsed = performance.now() - started
  assert.equal(rows31.length, 31)
  assert.equal(rowsAll.length, 1000)
  assert.ok(rowsFiltered.length > 0)
  assert.ok(elapsed < 200, `配置行构建耗时过高：${elapsed.toFixed(2)}ms`)
  // 同一配置名的说明对象复用同一个冻结对象，不在每行复制复杂响应式对象。
  const retention = rowsAll.find((row) => row.name === 'retention.ms')
  assert.equal(retention?.doc, KAFKA_CONFIG_DOCS['retention.ms'])
  assert.equal(Object.isFrozen(CONFIG_FILTERS), true)
})
