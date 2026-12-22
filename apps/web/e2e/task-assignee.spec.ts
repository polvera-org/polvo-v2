import { expect, test, type Page } from '@playwright/test'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
const file = (id: string) => `${polvo.home}/Polvo/My space/tasks/${id}/${id}.md`
const write = (id: string, text: string) => {
  mkdirSync(file(id).slice(0, file(id).lastIndexOf('/')), { recursive: true })
  writeFileSync(file(id), text)
}
const read = (id: string) => readFileSync(file(id), 'utf8')
const menu = '---\r\nstatus: todo # soon\r\nteam: "Kitchen"\r\n---\r\n# Update the menu\r\n\r\nNew prices.\r\n'
const task = (page: Page) => page.getByRole('region', { name: 'Task', exact: true })
const row = (page: Page, title: string) =>
  page.locator('[data-task]').filter({ has: page.getByRole('button', { name: title, exact: true }) })
const picker = (page: Page, name: string) => task(page).getByRole('button', { name: `Assignee of this task: ${name}` })
/** Chooses someone in the open task. */
const assign = async (page: Page, from: string, to: string) => {
  await picker(page, from).click()
  await page.locator('.menu:popover-open').getByRole('button', { name: to, exact: true }).click()
  await expect(picker(page, to)).toBeVisible()
}
/** The titles of all chats. */
const titles = async (page: Page): Promise<string[]> => {
  const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
  return spaces[0].threads.map(({ title }: { title: string }) => title)
}
const openTasks = (page: Page) => page.getByRole('button', { name: 'Tasks', exact: true }).first().click()

test.beforeEach(async ({ page }) => {
  polvo = await startPolvo(4291, 20)
  await signIn(page, polvo)
  await skipOnboarding(page)
  const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
  for (const name of ['Nuva', 'Research and Reports Specialist']) {
    const added = await page.request.post(`${polvo.url}/api/v1/spaces/${spaces[0].id}/agents`, {
      headers: { Origin: polvo.url },
      data: { name, role: 'Helps' },
    })
    expect(added.ok()).toBe(true)
  }
  write('menu', menu)
  await page.reload()
  await openTasks(page)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('a task is assigned, handed on and given back, and only its line changes', async ({ page }) => {
  await row(page, 'Update the menu').locator('.task-name').click()
  await expect(page.locator('.task-assignee')).toHaveCount(0)
  const assigned = (who: string) => menu.replace('"Kitchen"\r\n', `"Kitchen"\r\nassignee: ${who}\r\n`)

  await assign(page, 'Nobody', 'Nuva')
  await expect.poll(() => read('menu')).toBe(assigned('nuva'))
  await expect(row(page, 'Update the menu').getByRole('img', { name: 'Assigned to Nuva' })).toBeAttached()
  await assign(page, 'Nuva', 'You')
  await expect.poll(() => read('menu')).toBe(assigned('owner'))
  await assign(page, 'You', 'Nobody')
  await expect.poll(() => read('menu')).toBe(menu)

  // An agent assigns it in the file, and the open page shows it.
  write('menu', assigned('Nuva'))
  await expect(picker(page, 'Nuva')).toBeVisible()
  await expect(page.locator('.pv-content-bubble')).toHaveCount(0)
})

test('a chat goes to the assigned agent and has the title of the task', async ({ page }) => {
  await row(page, 'Update the menu').locator('.task-name').click()
  await assign(page, 'Nobody', 'Nuva')
  await task(page).getByRole('button', { name: 'Start chat' }).click()
  await expect(page.getByRole('textbox', { name: 'Message Nuva' })).toHaveValue('Work on the task /workspace/tasks/menu/menu.md')
  expect(await titles(page)).toContain('Update the menu')

  // Assigned to the owner, it asks which agent.
  await openTasks(page)
  await assign(page, 'Nuva', 'You')
  await task(page).getByRole('button', { name: 'Start chat' }).click()
  await expect(page.locator('.menu:popover-open').getByRole('button', { name: 'Nuva', exact: true })).toBeVisible()
})

test('a task called Main starts a chat beside the main one', async ({ page }) => {
  write('main', '---\nassignee: nuva\n---\n# Main\n')
  await row(page, 'Main').locator('.task-name').click()
  await task(page).getByRole('button', { name: 'Start chat' }).click()
  await expect(page.getByRole('textbox', { name: 'Message Nuva' })).toHaveValue('Work on the task /workspace/tasks/main/main.md')
  expect((await titles(page)).filter((title) => title !== 'Main')).toEqual(['New conversation'])
})

test('a name that no agent has is shown as it is written', async ({ page }) => {
  write('menu', '---\nstatus: doing\nassignee: Ana Maria\n---\n# Update the menu\n')
  await expect(row(page, 'Update the menu').getByText('Ana Maria')).toBeVisible()
  await row(page, 'Update the menu').locator('.task-name').click()
  await expect(picker(page, 'Ana Maria')).toBeVisible()
  await task(page).getByRole('button', { name: 'Start chat' }).click()
  await expect(page.locator('.menu:popover-open').getByRole('button', { name: 'Nuva', exact: true })).toBeVisible()
  await page.keyboard.press('Escape')
  await assign(page, 'Ana Maria', 'Polvo')
  await expect.poll(() => read('menu')).toBe('---\nstatus: doing\nassignee: polvo\n---\n# Update the menu\n')
})

/** Tasks with every kind of assignee. */
const seed = () => {
  write('menu', '---\nstatus: doing\norder: 1\nassignee: polvo\n---\n# Update the menu\n')
  write('news', '---\nstatus: doing\norder: 2\nassignee: nuva\n---\n# Write the news of the week, with the new opening hours and a picture of the terrace\n')
  write('bill', '---\nstatus: todo\norder: 1\nassignee: owner\n---\n# Pay the bill\n')
  write('hall', '---\nstatus: todo\norder: 2\n---\n# Clean the hall\n')
  write('call', '---\nstatus: todo\norder: 3\nassignee: Ana Maria\n---\n# Call the printer\n')
  write('report', '---\nstatus: done\nassignee: research-and-reports-specialist\n---\n# Report of the year\n')
  writeFileSync(file('menu').replace('menu.md', 'comments.jsonl'), '{"by":"owner","at":"2026-01-01T00:00:00Z","text":"Soon?"}\n')
}

test('the picture on a row says who it is, and opens the task like the rest of the row', async ({ page }) => {
  seed()
  const nuva = page.getByTitle('Nuva', { exact: true })
  await nuva.hover()
  await nuva.click()
  await expect(picker(page, 'Nuva')).toBeVisible()
})

test('pictures of every kind', async ({ page }) => {
  seed()
  await expect(page.locator('[data-task]')).toHaveCount(6)
  for (const view of ['Board', 'List']) {
    await page.getByRole('button', { name: view, exact: true }).click()
    await shots(page, `assignee-${view}`)
  }
  await row(page, 'Report of the year').locator('.task-name').click()
  await expect(picker(page, 'Research and Reports Specialist')).toBeVisible()
  await shots(page, 'assignee-open')
  await picker(page, 'Research and Reports Specialist').click()
  await shots(page, 'assignee-choices')
})

/** Every button of the bar can be tapped, and none lies on another. */
const barFits = async (page: Page, screen: number) => {
  let end = 0
  for (const button of await task(page).locator('.detail-bar').getByRole('button').all()) {
    const { x, width, height } = (await button.boundingBox())!
    expect(x, await button.innerHTML()).toBeGreaterThanOrEqual(end)
    expect(Math.min(width, height)).toBeGreaterThanOrEqual(40)
    end = x + width
  }
  expect(end).toBeLessThanOrEqual(screen)
  expect((await picker(page, '').boundingBox())!.width).toBeGreaterThanOrEqual(44)
  await expect(task(page).getByRole('button', { name: /^Start (a )?chat/ })).toBeVisible()
}

test.describe('on a phone', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } })

  test('a task is assigned with a finger, and the bar fits', async ({ page }) => {
    seed()
    await page.getByRole('button', { name: 'Board', exact: true }).tap()
    await expect(page.locator('[data-task]')).toHaveCount(3)
    await expect(page.getByRole('img', { name: 'Assigned to You' })).toBeVisible()
    await shots(page, 'assignee-phone-board')
    await page.getByRole('button', { name: 'List', exact: true }).tap()
    await row(page, 'Report of the year').locator('.task-name').tap()
    const button = picker(page, 'Research and Reports Specialist')
    await expect(button).toBeVisible()
    for (const width of [320, 360, 390]) {
      await page.setViewportSize({ width, height: 844 })
      await barFits(page, width)
    }
    await shots(page, 'assignee-long')
    await button.tap()
    const { x, width } = (await page.locator('.menu:popover-open').boundingBox())!
    expect(x + width).toBeLessThanOrEqual(390)
    await shots(page, 'assignee-menu')
    await page.locator('.menu:popover-open').getByRole('button', { name: 'You', exact: true }).tap()
    await expect(picker(page, 'You')).toBeVisible()
    await expect.poll(() => read('report')).toContain('assignee: owner\n')
  })

  test('a long name that no agent has leaves room for the rest of the bar', async ({ page }) => {
    const name = 'Somebody from the office of the printer'
    write('call', `---\nstatus: todo\nassignee: ${name}\n---\n# Call the printer\n`)
    await row(page, 'Call the printer').locator('.task-name').tap()
    await expect(picker(page, name)).toBeVisible()
    for (const width of [320, 360, 390]) {
      await page.setViewportSize({ width, height: 844 })
      await barFits(page, width)
    }
    await shots(page, 'assignee-unknown')
  })

  test('a slow save moves nothing in the bar', async ({ page }) => {
    await row(page, 'Update the menu').locator('.task-name').tap()
    await expect(picker(page, 'Nobody')).toBeVisible()
    await page.waitForTimeout(400)
    const buttons = task(page).locator('.detail-bar > button, .detail-title > button')
    const boxes = () => buttons.evaluateAll((all) => all.map((one) => JSON.stringify(one.getBoundingClientRect())))
    let answer = () => {}
    await page.route('**/api/v1/spaces/**', async (route) => {
      if (route.request().method() !== 'GET') await new Promise<void>((resolve) => (answer = resolve))
      await route.continue()
    })
    const saving = task(page).getByText('Saving…')
    for (const [width, to] of [[320, 'Nuva'], [360, 'Polvo'], [390, 'You']] as const) {
      await page.setViewportSize({ width, height: 844 })
      const before = await boxes()
      await picker(page, '').tap()
      await page.locator('.menu:popover-open').getByRole('button', { name: to, exact: true }).tap()
      await expect(saving).toBeAttached()
      expect(await boxes()).toEqual(before)
      await expect(saving).toHaveCSS('opacity', '1')
      expect(await boxes()).toEqual(before)
      const bar = (await task(page).locator('.detail-bar').boundingBox())!
      expect((await saving.boundingBox())!.y).toBeGreaterThanOrEqual(bar.y + bar.height)
      answer()
      await expect(saving).toHaveCount(0)
      expect(await boxes()).toEqual(before)
    }
  })

  test('the menu opens at the agent that is chosen', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 230 })
    write('menu', '---\nassignee: research-and-reports-specialist\n---\n# Update the menu\n')
    await row(page, 'Update the menu').locator('.task-name').tap()
    await picker(page, 'Research and Reports Specialist').tap()
    const menu = page.locator('.menu:popover-open')
    await expect(menu.getByRole('button', { name: 'Research and Reports Specialist' })).toBeInViewport({ ratio: 0.9 })
    await expect(menu.getByRole('button', { name: 'Nobody' })).not.toBeInViewport()
  })
})
