import { expect, type Page, type TestInfo } from '@playwright/test'

export async function resetApp(page: Page): Promise<void> {
  await page.goto('/projects')
  await page.evaluate(() => {
    ;(window as unknown as { __MIYO_E2E__: { reset: () => void } }).__MIYO_E2E__.reset()
  })
}

export async function seedApp(page: Page, fn: (e: any) => void): Promise<void> {
  await page.goto('/projects')
  await page.evaluate((seedSource) => {
    const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
    e.reset()
    // 函数在浏览器上下文执行，便于用例用真实的 helper 构造测试数据。
    new Function('e', `(${seedSource})(e)`)(e)
  }, fn.toString())
}

export async function createProjectUI(page: Page, name: string): Promise<void> {
  await page.goto('/projects')
  await page.getByRole('button', { name: '新建 API 项目' }).first().click()
  await page.getByPlaceholder('例如：电子商务后端 API').fill(name)
  await page.getByRole('button', { name: '创建', exact: true }).click()
  await expect(page.getByText(name, { exact: true }).first()).toBeVisible()
}

export async function waitForApp(page: Page): Promise<void> {
  await expect(page.locator('body')).toContainText(/Miyo/)
}

/**
 * 采集页面 console 错误与未捕获异常，失败时附到 Playwright 报告。
 * 用法：`const diag = collectDiagnostics(page)` → `afterEach` 或 `finally` 里
 * `await diag.attach(testInfo)`。非失败用例不产生噪音。
 */
export function collectDiagnostics(page: Page): {
  errors: string[]
  attach: (testInfo: TestInfo) => Promise<void>
} {
  const errors: string[] = []
  page.on('pageerror', (err) => errors.push(`[pageerror] ${err.message}`))
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(`[console.error] ${msg.text()}`)
  })
  return {
    errors,
    async attach(testInfo) {
      if (errors.length === 0) return
      await testInfo.attach('browser-console-errors', {
        body: errors.join('\n'),
        contentType: 'text/plain',
      })
    },
  }
}

/** 预置 @tauri-apps/plugin-dialog open() 的返回值（本地包安装 / 导入流程）。 */
export async function setDialogPick(page: Page, path: string | null): Promise<void> {
  await page.evaluate((p) => {
    ;(window as unknown as { __MIYO_E2E__: { dialogPick?: string | null } }).__MIYO_E2E__.dialogPick = p
  }, path)
}

/** 读取内存 Mock 后端状态（测试断言真实数据流，不做 UI 文本猜测）。 */
export async function getState<T = any>(page: Page): Promise<T> {
  return page.evaluate(() => {
    const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
    return JSON.parse(JSON.stringify(e.state))
  })
}

/** 读取 IPC 调用记录（验证命令确实经过同一数据流）。 */
export async function getCalls(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
    return [...e.calls]
  })
}
