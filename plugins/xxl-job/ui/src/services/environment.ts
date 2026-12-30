export type EnvironmentKey = 'development' | 'testing' | 'staging' | 'production'

export interface InstanceEnvironmentSource {
  name?: string | null
  base_url?: string | null
  is_production?: boolean
}

export function environmentKeyForInstance(source: InstanceEnvironmentSource): EnvironmentKey {
  const text = `${source.name ?? ''} ${source.base_url ?? ''}`.toLowerCase()
  if (source.is_production || /prod|生产|live/.test(text)) return 'production'
  if (/stag|pre|预发|灰度/.test(text)) return 'staging'
  if (/test|uat|qa|测试/.test(text)) return 'testing'
  return 'development'
}
