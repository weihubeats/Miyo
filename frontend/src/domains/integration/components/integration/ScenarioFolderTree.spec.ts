/**
 * ScenarioFolderTree：
 * - 递归渲染多级目录与缩进引导线（按 expanded 展开 / 折叠）；
 * - 「全部场景」「未分类」两行常驻；
 * - 行点击 → select + toggle 事件；箭头点击 → 仅 toggle 事件（不触发 select）；
 * - 目录操作菜单（⋯ / 右键）：运行 / 新建子目录 / 重命名 / 删除；
 *   新建子目录 / 重命名走行内输入（Enter 提交 createConfirm / renameConfirm，Esc 取消）；
 * - 空目录引导「先建一个」可点 → 行内新建输入行；
 * - 拖拽防环 + SortableJS 拖拽视觉类与跨目录/同级排序回调。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { useLocaleStore } from '@/stores/locale'
import { buildFolderTree } from '@/domains/integration/utils/folderTree'
import type { ScenarioFolder, ScenarioLibraryItem } from '@/types/miyoApi'
import ScenarioFolderTree from '@/domains/integration/components/integration/ScenarioFolderTree.vue'
import ScenarioFolderTreeRaw from '@/domains/integration/components/integration/ScenarioFolderTree.vue?raw'

function folder(
  id: string,
  parent_id: string | null,
  name: string,
  sort_order = 0,
): ScenarioFolder {
  return {
    id,
    project_id: 'p-1',
    parent_id,
    name,
    sort_order,
    created_at: '',
    updated_at: '',
  }
}

const folders = [
  folder('ecom', null, '电商业务', 0),
  folder('user', 'ecom', '用户中心', 0),
  folder('other', null, '其他测试', 1),
]

const scenarios = [
  { id: 's-ecom-1', folder_id: 'ecom', name: '下单链路', last_run: null },
  { id: 's-user-1', folder_id: 'user', name: '登录链路', last_run: null },
  { id: 's-free-1', folder_id: null, name: '未归属场景', last_run: null },
] as unknown as ScenarioLibraryItem[]

function mountTree(
  options: {
    selectedId?: string | null
    expanded?: string[]
    scenarios?: ScenarioLibraryItem[]
    showLeaves?: boolean
  } = {},
) {
  return mount(ScenarioFolderTree, {
    props: {
      nodes: buildFolderTree(folders, [] as ScenarioLibraryItem[]),
      scenarios: options.scenarios ?? scenarios,
      selectedId: options.selectedId ?? null,
      expanded: options.expanded ?? [],
      showLeaves: options.showLeaves ?? false,
      totalCount: 3,
      uncategorized: 1,
      filteredCount: 3,
      canMoveFolder: (id: string, parentId: string | null) =>
        parentId === null || !(id === 'ecom' && parentId === 'user'),
    },
    global: { provide: { scenarioDrag: { kind: null, ids: [] } } },
  })
}

async function openFolderMenuAndClick(
  w: ReturnType<typeof mountTree>,
  folderName: string,
  key: string,
) {
  const row = w.findAll('.sft-folder-row').find((r) => r.text().includes(folderName))!
  await row.find('.sft-actions button').trigger('click')
  await w.vm.$nextTick()
  const menuItem = document.body.querySelector<HTMLButtonElement>(
    `.miyo-menu-item[id$="-item-${key}"]`,
  )
  expect(menuItem).toBeTruthy()
  menuItem!.click()
  await w.vm.$nextTick()
}

describe('ScenarioFolderTree', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    document.body.innerHTML = ''
  })

  it('未展开时只渲染根级目录；展开后渲染子目录与缩进引导线', () => {
    const collapsed = mountTree()
    const names = collapsed.findAll('.sft-name').map((n) => n.text())
    expect(names).toContain('电商业务')
    expect(names).toContain('其他测试')
    expect(names).not.toContain('用户中心')

    const expanded = mountTree({ expanded: ['ecom'] })
    const expandedNames = expanded.findAll('.sft-name').map((n) => n.text())
    expect(expandedNames).toContain('用户中心')
    expect(expanded.find('.sft-children').exists()).toBe(true)
  })

  it('点击文件夹行 = 选中 + 展开/收起（select + toggle）；箭头只发 toggle', async () => {
    const w = mountTree()
    const ecomRow = w.findAll('.sft-folder-row').find((r) => r.text().includes('电商业务'))!
    await ecomRow.trigger('click')
    expect(w.emitted('select')?.at(-1)).toEqual(['ecom'])
    expect(w.emitted('toggle')?.at(-1)).toEqual(['ecom'])
    // 箭头：只 toggle，不 select。
    await ecomRow.find('.sft-chevron').trigger('click')
    const selects = w.emitted('select') ?? []
    expect(selects.at(-1)).toEqual(['ecom'])
    expect((w.emitted('toggle') ?? []).length).toBe(2)
    // 无内容目录：无展开箭头，点击仍 select + toggle。
    const other = w.findAll('.sft-folder-row').find((r) => r.text().includes('其他测试'))!
    await other.trigger('click')
    expect(w.emitted('select')?.at(-1)).toEqual(['other'])
  })

  it('「全部场景」与「未分类」行分别发 select(null) / select(\'\')；未分类可展开场景叶子', async () => {
    const w = mountTree()
    await w.find('.sft-row-root').trigger('click')
    expect(w.emitted('select')?.at(-1)).toEqual([null])
    await w.find('.sft-row-leaf').trigger('click')
    expect(w.emitted('select')?.at(-1)).toEqual([''])
    expect(w.emitted('toggle')?.at(-1)).toEqual(['uncategorized'])
    // 列表态（showLeaves=false）：叶子收起
    expect(w.findAll('.sft-scen').length).toBe(0)
    // 编辑态（showLeaves=true）：叶子可见，点击打开场景。
    const w2 = mountTree({ expanded: ['uncategorized'], showLeaves: true })
    const leaf = w2.findAll('.sft-scen').find((r) => r.text().includes('未归属场景'))
    expect(leaf).toBeTruthy()
    await leaf!.trigger('click')
    expect(w2.emitted('openScenario')?.at(-1)).toEqual(['s-free-1'])
  })

  it('编辑态（showLeaves）展开的文件夹挂场景叶子；点击叶子打开场景，菜单支持收藏/复制/重命名/删除', async () => {
    const w = mountTree({ expanded: ['ecom'], showLeaves: true })
    const leaf = w.findAll('.sft-scen').find((r) => r.text().includes('下单链路'))
    expect(leaf).toBeTruthy()
    await leaf!.trigger('click')
    expect(w.emitted('openScenario')?.at(-1)).toEqual(['s-ecom-1'])
    expect(w.findAll('.sft-scen').length).toBe(1)

    await leaf!.find('.sft-actions button').trigger('click')
    await w.vm.$nextTick()
    const favItem = document.body.querySelector<HTMLButtonElement>(
      '.miyo-menu-item[id$="-item-favorite-scenario"]',
    )
    expect(favItem).toBeTruthy()
    favItem!.click()
    await w.vm.$nextTick()
    expect(w.emitted('favoriteScenario')?.at(-1)?.[0]).toMatchObject({ id: 's-ecom-1' })

    await leaf!.find('.sft-actions button').trigger('click')
    await w.vm.$nextTick()
    const copyItem = document.body.querySelector<HTMLButtonElement>(
      '.miyo-menu-item[id$="-item-duplicate-scenario"]',
    )
    expect(copyItem).toBeTruthy()
    copyItem!.click()
    await w.vm.$nextTick()
    expect(w.emitted('duplicateScenario')?.at(-1)?.[0]).toMatchObject({ id: 's-ecom-1' })

    await leaf!.find('.sft-actions button').trigger('click')
    await w.vm.$nextTick()
    const renameItem = document.body.querySelector<HTMLButtonElement>(
      '.miyo-menu-item[id$="-item-rename-scenario"]',
    )
    expect(renameItem).toBeTruthy()
    renameItem!.click()
    await w.vm.$nextTick()
    const renameInput = w.find('.sft-scen input')
    expect(renameInput.exists()).toBe(true)
    await renameInput.setValue('下单主链路')
    await renameInput.trigger('keydown.enter')
    expect(w.emitted('renameScenario')?.at(-1)?.[0]).toMatchObject({ id: 's-ecom-1' })
    expect(w.emitted('renameScenario')?.at(-1)?.[1]).toBe('下单主链路')

    await w.findAll('.sft-scen').find((r) => r.text().includes('下单链路'))!.find('.sft-actions button').trigger('click')
    await w.vm.$nextTick()
    const delItem = document.body.querySelector<HTMLButtonElement>(
      '.miyo-menu-item[id$="-item-delete-scenario"]',
    )
    expect(delItem).toBeTruthy()
    delItem!.click()
    await w.vm.$nextTick()
    expect(w.emitted('deleteScenario')?.at(-1)?.[0]).toMatchObject({ id: 's-ecom-1' })
  })

  it('更多菜单操作：运行目录 / 删除发出对应事件；新建子目录 / 重命名走行内输入', async () => {
    const w = mountTree({ expanded: ['ecom'] })
    await openFolderMenuAndClick(w, '电商业务', 'run')
    expect(w.emitted('run')?.at(-1)).toEqual(['ecom'])

    // 新建子目录：行内输入行出现在子树中，Enter 提交 createConfirm。
    await openFolderMenuAndClick(w, '电商业务', 'subfolder')
    const editRow = w.find('.sft-edit-row')
    expect(editRow.exists()).toBe(true)
    const input = editRow.find('input')
    await input.setValue('订单中心')
    await input.trigger('keydown.enter')
    expect(w.emitted('createConfirm')?.at(-1)).toEqual(['ecom', '订单中心'])
    expect(w.find('.sft-edit-row').exists()).toBe(false)

    // 重命名：输入行预填原名称，Enter 提交 renameConfirm。
    await openFolderMenuAndClick(w, '电商业务', 'rename')
    const renameInput = w.find('.sft-folder-row input')
    expect(renameInput.exists()).toBe(true)
    expect((renameInput.element as HTMLInputElement).value).toBe('电商业务')
    await renameInput.setValue('电商业务中心')
    await renameInput.trigger('keydown.enter')
    expect(w.emitted('renameConfirm')?.at(-1)?.[0]).toMatchObject({ id: 'ecom' })
    expect(w.emitted('renameConfirm')?.at(-1)?.[1]).toBe('电商业务中心')

    // 删除：触发 remove
    await openFolderMenuAndClick(w, '电商业务', 'delete')
    expect(w.emitted('remove')?.at(-1)?.[0]).toMatchObject({ id: 'ecom' })
  })

  it('行内新建：Esc 取消；空名 Enter 不提交', async () => {
    const w = mountTree({ expanded: ['ecom'] })
    await openFolderMenuAndClick(w, '电商业务', 'subfolder')
    const input = w.find('.sft-edit-row input')
    await input.setValue('草稿')
    await input.trigger('keydown.esc')
    expect(w.find('.sft-edit-row').exists()).toBe(false)
    expect(w.emitted('createConfirm')).toBeUndefined()

    await openFolderMenuAndClick(w, '电商业务', 'subfolder')
    await w.find('.sft-edit-row input').setValue('   ')
    await w.find('.sft-edit-row input').trigger('keydown.enter')
    expect(w.emitted('createConfirm')).toBeUndefined()
    expect(w.find('.sft-edit-row').exists()).toBe(false)
  })

  it('头部按钮与空状态引导触发行内根级新建及新建场景', async () => {
    const w = mountTree()
    await w.findAll('.sft-head button').at(-1)!.trigger('click')
    expect(w.find('.sft-edit-row').exists()).toBe(true)
    await w.find('.sft-edit-row input').setValue('新目录')
    await w.find('.sft-edit-row input').trigger('keydown.enter')
    expect(w.emitted('createConfirm')?.at(-1)).toEqual([null, '新目录'])

    await w.find('.sft-head button').trigger('click')
    expect(w.emitted('createScenario')?.at(-1)).toEqual([null])

    await openFolderMenuAndClick(w, '电商业务', 'new-scenario')
    expect(w.emitted('createScenario')?.at(-1)).toEqual(['ecom'])

    const empty = mount(ScenarioFolderTree, {
      props: {
        nodes: buildFolderTree([], [] as ScenarioLibraryItem[]),
        selectedId: null,
        expanded: [],
        totalCount: 0,
        uncategorized: 0,
        filteredCount: 0,
        canMoveFolder: () => true,
      },
      global: { provide: { scenarioDrag: { kind: null, ids: [] } } },
    })
    const guide = empty.find('.sft-empty-btn')
    expect(guide.exists()).toBe(true)
    await guide.trigger('click')
    expect(empty.find('.sft-edit-row').exists()).toBe(true)
  })

  it('拖拽防环与 SortableJS 视觉配置对齐接口树', () => {
    const w = mountTree({ expanded: ['ecom'] })
    const canMove = w.props('canMoveFolder') as (a: string, b: string | null) => boolean
    expect(canMove('ecom', 'user')).toBe(false)
    expect(canMove('other', 'ecom')).toBe(true)

    expect(ScenarioFolderTreeRaw).toMatch(/ghostClass:\s*'sft-row-ghost'/)
    expect(ScenarioFolderTreeRaw).toMatch(/dragClass:\s*'sft-row-dragging'/)
    expect(ScenarioFolderTreeRaw).toMatch(/forceFallback:\s*true/)
    expect(ScenarioFolderTreeRaw).toMatch(/:global\(\.sft-row-ghost\)\s*\{/)
    expect(ScenarioFolderTreeRaw).toMatch(/:global\(\.sft-row-dragging\)\s*\{/)
  })

  it('目录状态点按子树汇总：失败优先', () => {
    const items = [
      {
        id: 's-1',
        project_id: 'p-1',
        name: '失败场景',
        description: '',
        category: '',
        folder_id: 'user',
        tags: [],
        favorite: false,
        sort_order: 0,
        steps: [],
        created_at: '',
        updated_at: '',
        last_run: {
          id: 'r1',
          scenario_id: 's-1',
          environment_id: null,
          finished_at: '2026-01-01T00:00:00Z',
          duration_ms: 1,
          total_steps: 1,
          ok_count: 0,
          fail_count: 1,
          skipped_count: 0,
          cancelled: false,
          stopped_on_failure: false,
        },
      },
    ] as ScenarioLibraryItem[]
    const w = mount(ScenarioFolderTree, {
      props: {
        nodes: buildFolderTree(folders, items),
        selectedId: null,
        expanded: ['ecom'],
        totalCount: 1,
        uncategorized: 0,
        filteredCount: 1,
        canMoveFolder: () => true,
      },
      global: { provide: { scenarioDrag: { kind: null, ids: [] } } },
    })
    const ecomRow = w.findAll('.sft-folder-row').find((r) => r.text().includes('电商业务'))!
    expect(ecomRow.find('.sft-dot').classes()).toContain('fail')
  })
})
