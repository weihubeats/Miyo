/**
 * useWorkflowScript：WorkflowEditor 脚本视图的数据与动作（脚本生成 / 反向解析 /
 * 导出 / 复制 / 脱敏）。把原组件脚本模式约 400 行逻辑收敛为可独立测试的组合式。
 */
import { computed, type Ref } from 'vue'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import type { useWorkspaceStore } from '@/stores/workspace'
import type { useMiyoApi } from '@/composables/useMiyoApi'
import type { useToast } from '@/composables/useToast'
import { generateScenarioScript, type ScriptAuth, type ScriptStep } from '@/utils/scenarioScript'
import { EXPORT_PLACEHOLDER, isSensitiveKeyName, redactJsonText, redactUrlQuery } from '@/utils/exportRedact'
import { exportRedactSensitive } from '@/utils/exportPrefs'
import { parseScenarioScript, ScriptParseError } from '@/utils/scenarioScriptParse'
import { copyText } from '@/utils/clipboard'
import { mergedVariableMap } from '@/utils/environment'
import { errorText } from '@/utils/errorText'
import type { Endpoint, ScenarioAssertionRule, ScenarioExtractRule } from '@/types/miyoApi.d'
import type { EditorStep } from '@/domains/integration/components/integration/editorTypes'

export interface UseWorkflowScriptDeps {
  workspace: ReturnType<typeof useWorkspaceStore>
  api: ReturnType<typeof useMiyoApi>
  toast: ReturnType<typeof useToast>
  t: (key: string, params?: Record<string, string | number>) => string
  scriptDraft: Ref<string>
  steps: Ref<EditorStep[]>
  name: Ref<string>
  stopOnFailure: () => boolean
  endpointOf: (s: EditorStep) => Endpoint | null
  stepTitle: (s: EditorStep) => string
  urlTemplateFor: (ep: Endpoint) => string
  newStepKey: () => string
  emptyInline: () => EditorStep['inline']
}

export function useWorkflowScript(deps: UseWorkflowScriptDeps) {
  const {
    workspace, api, toast, t, scriptDraft, steps, name, stopOnFailure,
    endpointOf, stepTitle, urlTemplateFor, newStepKey, emptyInline,
  } = deps

  const mergedVars = computed(() =>
    mergedVariableMap({
      globalVariables: workspace.globalVariables,
      projectVariables: workspace.project?.variables ?? null,
      env: workspace.environments.find((e) => e.id === workspace.activeEnvId),
    }),
  )

  function staticAuth(auth: import('@/types/miyoApi.d').AuthSpec): {
    auth: ScriptAuth | null
    unsupported: string | null
  } {
    switch (auth.type) {
      case 'bearer':
        return { auth: { kind: 'bearer', token: auth.token }, unsupported: null }
      case 'basic':
        return { auth: { kind: 'basic', username: auth.username, password: auth.password }, unsupported: null }
      case 'apikey':
        return auth.in === 'header'
          ? { auth: { kind: 'apikey_header', key: auth.key, value: auth.value }, unsupported: null }
          : { auth: { kind: 'apikey_query', key: auth.key, value: auth.value }, unsupported: null }
      case 'oauth2':
        return { auth: null, unsupported: 'OAuth2' }
      case 'digest':
        return { auth: null, unsupported: 'Digest' }
      case 'hawk':
        return { auth: null, unsupported: 'Hawk' }
      case 'awsv4':
        return { auth: null, unsupported: 'AWS SigV4' }
      case 'hmac':
        return { auth: null, unsupported: 'HMAC' }
      case 'dynamic_signature':
        return { auth: null, unsupported: 'DynamicSignature' }
      default:
        return { auth: null, unsupported: null }
    }
  }

  /**
   * 步骤 → 脚本入参。`redact`（导出用）= 敏感值以占位符生成：
   * 真实 Token / 密码不写入导出的 .mjs；应用内 scriptDraft 保持明文。
   */
  function toScriptSteps(redact = false): ScriptStep[] {
    const redactKv = (items: { key: string; value: string }[]) =>
      redact
        ? items.map((kv) =>
            isSensitiveKeyName(kv.key) && kv.value ? { ...kv, value: EXPORT_PLACEHOLDER } : kv,
          )
        : items
    const redactAuth = <T extends { kind: string; token?: string; password?: string; value?: string; key?: string }>(
      a: T | null,
    ): T | null =>
      redact && a
        ? ({
            ...a,
            ...(a.token !== undefined && a.token ? { token: EXPORT_PLACEHOLDER } : {}),
            ...(a.password !== undefined && a.password ? { password: EXPORT_PLACEHOLDER } : {}),
            ...(a.value !== undefined && a.value ? { value: EXPORT_PLACEHOLDER } : {}),
          } as T)
        : a
    const redactBodyRaw = (raw: string | null) => (redact && raw ? redactJsonText(raw) : raw)
    const redactUrl = (u: string) => (redact ? redactUrlQuery(u) : u)

    return steps.value.map((s) => {
      const ep = s.kind === 'ref' ? endpointOf(s) : null
      if (s.kind === 'inline') {
        const body = s.inline.spec.body
        const kind = body.mode
        const enabledHeaders = redactKv(
          s.inline.spec.headers.filter((h) => h.enabled).map((h) => ({ key: h.key, value: h.value })),
        )
        const auth = staticAuth(s.inline.spec.auth)
        return {
          name: stepTitle(s),
          method: s.inline.method,
          url: redactUrl(s.inline.url),
          params: redactKv(
            s.inline.spec.params.filter((p) => p.enabled).map((p) => ({ key: p.key, value: p.value })),
          ),
          headers: enabledHeaders,
          auth: redactAuth(auth?.auth ?? null),
          authUnsupported: auth?.unsupported ?? null,
          body:
            body.mode === 'json' || body.mode === 'text'
              ? redactBodyRaw(body.raw)
              : body.mode === 'graphql'
                ? body.spec.query
                : null,
          bodyFields: redactKv(
            (body.mode === 'urlencoded' || body.mode === 'multipart'
              ? body.fields.filter((f) => f.enabled).map((f) => ({ key: f.key, value: f.value }))
              : []) as { key: string; value: string }[],
          ),
          bodyFileFields:
            body.mode === 'multipart' ? body.fields.filter((f) => f.value_type === 'file_path').map((f) => f.key) : [],
          bodyVariables: body.mode === 'graphql' ? (redact ? redactJsonText(body.spec.variables) : body.spec.variables) : '',
          bodyPath: body.mode === 'binary' ? body.path : '',
          bodyKind: kind === 'none' ? 'none' : (kind as ScriptStep['bodyKind']),
          condition: s.condition,
          loop: s.loop,
          waitMs: s.waitMs,
          parallel: s.parallel,
          extract: s.extract as ScenarioExtractRule[],
          assertions: s.assertions as unknown as ScenarioAssertionRule[],
        }
      }
      if (!ep) {
        return {
          name: stepTitle(s),
          method: 'GET',
          url: '',
          headers: [],
          body: null,
          bodyKind: 'none' as const,
          extract: s.extract as ScenarioExtractRule[],
          assertions: s.assertions as unknown as ScenarioAssertionRule[],
        }
      }
      const auth = staticAuth(ep.request.auth)
      const body = ep.request.body
      return {
        name: stepTitle(s),
        method: ep.method,
        url: redactUrl(urlTemplateFor(ep)),
        params: redactKv(ep.request.params.filter((p) => p.enabled).map((p) => ({ key: p.key, value: p.value }))),
        headers: redactKv(ep.request.headers.filter((h) => h.enabled).map((h) => ({ key: h.key, value: h.value }))),
        auth: redactAuth(auth?.auth ?? null),
        authUnsupported: auth?.unsupported ?? null,
        body:
          body.mode === 'json' || body.mode === 'text'
            ? redactBodyRaw(body.raw)
            : body.mode === 'graphql'
              ? body.spec.query
              : null,
        bodyFields: redactKv(
          (body.mode === 'urlencoded' || body.mode === 'multipart'
            ? body.fields.filter((f) => f.enabled).map((f) => ({ key: f.key, value: f.value }))
            : []) as { key: string; value: string }[],
        ),
        bodyFileFields:
          body.mode === 'multipart' ? body.fields.filter((f) => f.value_type === 'file_path').map((f) => f.key) : [],
        bodyVariables:
          body.mode === 'graphql' ? (redact ? redactJsonText(body.spec.variables) : body.spec.variables) : '',
        bodyPath: body.mode === 'binary' ? body.path : '',
        bodyKind: body.mode === 'none' ? 'none' : (body.mode as ScriptStep['bodyKind']),
        condition: s.condition,
        loop: s.loop,
        waitMs: s.waitMs,
        parallel: s.parallel,
        extract: s.extract as ScenarioExtractRule[],
        assertions: s.assertions as unknown as ScenarioAssertionRule[],
      }
    })
  }

  function generateScriptText(redact = false): string {
    return generateScenarioScript(name.value.trim() || t('integration.newName'), toScriptSteps(redact), {
      base: mergedVars.value['base_url'] ?? '',
      stopOnFailure: stopOnFailure(),
      envDefaults: Object.fromEntries(
        Object.entries(mergedVars.value).filter(([k]) => !k.startsWith('$')),
      ),
    })
  }

  async function regenerateScript(): Promise<void> {
    scriptDraft.value = generateScriptText()
  }

  /** 应用脚本到步骤（反向解析；内联步骤形态）。 */
  function applyScriptToSteps(): void {
    try {
      const parsed = parseScenarioScript(scriptDraft.value)
      steps.value = parsed.steps.map((p) => {
        const inlineStep = emptyInline()
        inlineStep.method = p.method || 'GET'
        inlineStep.url = p.url
        inlineStep.spec.body =
          p.bodyKind === 'json'
            ? { mode: 'json', raw: p.body ?? '' }
            : p.bodyKind === 'text'
              ? { mode: 'text', raw: p.body ?? '' }
              : p.bodyKind === 'graphql'
                ? { mode: 'graphql', spec: { query: p.body ?? '', variables: p.bodyVariables, operation_name: '' } }
                : p.bodyKind === 'urlencoded'
                  ? {
                      mode: 'urlencoded',
                      fields: p.bodyFields.map((f) => ({ key: f.key, value: f.value, enabled: true, description: '', field_type: 'string' as const, required: true, example: '' })),
                    }
                  : { mode: 'none' }
        inlineStep.spec.params = p.params.map((f) => ({ key: f.key, value: f.value, enabled: true, description: '', field_type: 'string' as const, required: true, example: '' }))
        inlineStep.spec.headers = p.headers.map((f) => ({ key: f.key, value: f.value, enabled: true, description: '', field_type: 'string' as const, required: true, example: '' }))
        return {
          key: newStepKey(),
          enabled: true,
          kind: 'inline' as const,
          endpointId: null,
          name: p.name,
          inline: inlineStep,
          extract: p.extract.map((e) => ({ name: e.name, from: e.from, path: e.path })),
          condition: null,
          loop: null,
          waitMs: null,
          parallel: false,
          overrides: null,
          retry: null,
          assertions: p.assertions.map((a) => ({
            name: a.name ?? '',
            type: a.type ?? 'status',
            path: a.path ?? '',
            op: a.op ?? 'eq',
            expected: a.expected == null ? '' : String(a.expected),
          })),
        }
      })
      toast.success(t('integration.saved'))
    } catch (err) {
      if (err instanceof ScriptParseError) {
        toast.error(t('importdlg.parseFail'), { message: err.message })
      } else {
        toast.error(t('integration.saveFail'), {
          message: errorText(err),
        })
      }
    }
  }

  async function exportScript(): Promise<void> {
    try {
      const dir = await openDialog({ directory: true, title: t('scenario.scriptExportTitle') })
      if (!dir || Array.isArray(dir)) return
      const base = (name.value.trim() || t('integration.newName')).replace(/[\\/:*?"<>|\s]+/g, '_') || 'scenario'
      const path = await api.joinPath(dir, `${base}.mjs`)
      // 导出用脱敏再生成（不用 scriptDraft 原文）：真实凭证不写入 .mjs。
      await api.writeTextFile(path, generateScriptText(exportRedactSensitive.value))
      toast.success(t('scenario.scriptExported'), { message: path })
    } catch (err) {
      toast.error(t('scenario.scriptExportFail'), {
        message: errorText(err),
      })
    }
  }

  async function copyScript(): Promise<void> {
    try {
      await copyText(scriptDraft.value)
      toast.success(t('scenario.scriptCopied'))
    } catch {
      toast.error(t('scenario.scriptCopyFail'))
    }
  }

  return {
    mergedVars,
    generateScriptText,
    regenerateScript,
    applyScriptToSteps,
    exportScript,
    copyScript,
  }
}
