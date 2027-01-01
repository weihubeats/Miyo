/**
 * E2E 模式的 @tauri-apps/plugin-dialog 替身：返回测试通过
 * `window.__MIYO_E2E__.dialogPick` 预置的路径，未设置时等同于用户取消。
 */
function pick(): string | string[] | null {
  const e = (window as unknown as { __MIYO_E2E__?: { dialogPick?: string | string[] | null } })
    .__MIYO_E2E__
  return e?.dialogPick ?? null
}

export async function open(): Promise<string | string[] | null> {
  return pick()
}

export async function save(): Promise<string | null> {
  const v = pick()
  return Array.isArray(v) ? v[0] ?? null : v
}

export async function ask(): Promise<boolean> {
  return true
}

export async function confirm(): Promise<boolean> {
  return true
}

export async function message(): Promise<void> {}
