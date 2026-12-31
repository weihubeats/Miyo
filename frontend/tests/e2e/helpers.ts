import { expect, type Page } from '@playwright/test'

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
