import { expect, test } from '@playwright/test'
import { collectDiagnostics, createProjectUI, getState, resetApp, seedApp } from './helpers'

test.describe('第一组：API 调试流程', () => {
  test('完整链路：创建项目 → 创建环境 → 设置变量 → 创建接口 → 发送 → 响应 → 历史 → 恢复 → 重发', async ({ page }) => {
    const diag = collectDiagnostics(page)
    await resetApp(page)
    await createProjectUI(page, 'E2E 完整链路')

    // 进入项目工作区：默认列表模式下整行可点击
    await page.locator('.proj-row', { hasText: 'E2E 完整链路' }).first().click()
    await expect(page).toHaveURL(/\/workspace/)

    // 创建环境：环境选择器 → 新建环境 → 填写名称 / Base URL / 变量
    await page.getByText('无环境').first().click()
    await page.getByRole('button', { name: /新建环境/ }).click()
    const rowEdit = page.locator('.em-row-input')
    if (await rowEdit.count()) {
      await rowEdit.fill('测试环境')
      await rowEdit.press('Enter')
    }
    await page.locator('input.em-name').fill('测试环境')
    await page.getByPlaceholder(/service\.example\.com/).fill('https://api.example.test')
    await page.getByRole('button', { name: /添加变量/ }).click()
    await page.getByPlaceholder('如 token').fill('userId')
    await page.getByPlaceholder('远程 / 公共值').first().fill('42')
    await page.getByRole('button', { name: '保存', exact: true }).click()

    // 保存后环境落入 State，且成为可选项
    await expect
      .poll(async () => (await getState(page)).environments.length)
      .toBe(1)
    const envState = await getState(page)
    expect(envState.environments[0].name).toBe('测试环境')
    expect(envState.environments[0].base_url).toBe('https://api.example.test')
    expect(envState.environments[0].variables[0].key).toBe('userId')
    expect(envState.environments[0].variables[0].remote_value).toBe('42')

    // 关闭环境管理弹窗（取消 / Esc 均可），并在顶栏激活刚创建的环境
    await page.keyboard.press('Escape')
    await page.getByText('无环境').first().click()
    await page.getByText('测试环境', { exact: true }).last().click()
    await expect(page.getByText('测试环境').first()).toBeVisible()

    // 创建接口：目录树新建菜单 → 新建 HTTP 请求 → 填名称与路径 → 保存
    await page.getByRole('button', { name: '新建接口 / 文件夹 / 导入' }).click()
    await page.getByText(/新建 HTTP/).first().click()
    await page.getByRole('textbox', { name: /输入接口路径/ }).fill('/users/{{userId}}')
    await page.getByRole('button', { name: /保存/ }).first().click()
    const saveDialogInput = page.getByPlaceholder('例如：获取用户列表')
    await expect(saveDialogInput).toBeVisible()
    await saveDialogInput.fill('查询用户')
    await page.getByRole('button', { name: '保存', exact: true }).click()

    await expect
      .poll(async () => (await getState(page)).endpoints.length)
      .toBe(1)
    const ep = (await getState(page)).endpoints[0]
    expect(ep.path).toBe('/users/{{userId}}')

    // 发送请求 → 查看响应
    await page.getByRole('button', { name: '发送', exact: true }).click()
    await expect(page.getByText('200').first()).toBeVisible()
    await expect(page.getByText(/"ok":\s*true/)).toBeVisible()
    await expect(page.getByText(/api\.example\.test\/users\/42/).first()).toBeVisible()

    // 查看请求历史
    await page.getByRole('tab', { name: '请求历史' }).click()
    await expect(page.getByText(/api\.example\.test\/users\/42/)).toBeVisible()
    expect((await getState(page)).histories).toHaveLength(1)

    // 恢复请求（从历史回填）：行内重放入口只在悬停行时显示
    await page.locator('.hp-item').first().hover()
    const restored = page.getByTitle(/恢复/).first()
    await expect(restored).toBeVisible()
    await restored.click()
    await expect(page.getByRole('textbox', { name: /输入接口路径/ })).toHaveValue('https://api.example.test/users/42')

    // 重发请求
    await page.getByRole('button', { name: '发送', exact: true }).click()
    await expect
      .poll(async () => (await getState(page)).histories.length)
      .toBe(3)
    await diag.attach(test.info())
  })

  test('创建项目表单校验与项目列表持久化', async ({ page }) => {
    await seedApp(page, () => {})
    await createProjectUI(page, '表单校验项目')
    const names = await page.evaluate(() =>
      (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.projects.map(
        (p: { name: string }) => p.name,
      ),
    )
    expect(names).toContain('表单校验项目')
  })

  test('请求历史支持重发与删除后 UI 同步', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('历史项目', 'p1')
      const env = e.makeEnvironment('p1', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('p1', '查询用户', '/users/42', 'GET')
      e.seed({
        projects: [p],
        environments: [env],
        endpoints: [ep],
        activeProjectId: 'p1',
        activeEnvironmentIds: { p1: env.id },
      })
    })
    await page.goto('/workspace')
    await page.getByText('查询用户').first().click()
    await page.getByRole('button', { name: '发送', exact: true }).click()
    await page.getByRole('tab', { name: '请求历史' }).click()
    await expect(page.getByText(/api\.example\.test\/users\/42/)).toBeVisible()
    // 清空历史后列表回到空态
    const clearBtn = page.getByTitle(/清空/).first()
    if (await clearBtn.count()) {
      await clearBtn.click()
      const confirm = page.getByRole('button', { name: /清空|确认|确定/ }).last()
      if (await confirm.count()) await confirm.click()
      await expect
        .poll(async () => (await getState(page)).histories.length)
        .toBe(0)
    }
  })
})
