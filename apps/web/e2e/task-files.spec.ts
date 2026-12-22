import { expect, test, type Page } from '@playwright/test'
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'
import { shots, signIn, skipOnboarding, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let folder: string
const read = (name: string) => readFileSync(`${folder}/${name}`, 'utf8')
const write = (name: string, text: string | Buffer) => {
  mkdirSync(dirname(`${folder}/${name}`), { recursive: true })
  writeFileSync(`${folder}/${name}`, text)
}
const task = (body: string) => `---\nstatus: todo\norder: 1000\n---\n# Menu\n\n${body}\n`
const open = (page: Page) => page.getByRole('region', { name: 'Task', exact: true })
const description = (page: Page) => open(page).getByRole('textbox', { name: 'Description' })
const strip = (page: Page) => open(page).getByRole('list', { name: 'Files and links' }).getByRole('listitem')
const openTasks = (page: Page) => page.getByRole('button', { name: 'Tasks', exact: true }).first().click()
const pictures = (page: Page) => open(page).getByRole('list', { name: 'Pictures' }).getByRole('button')
/** A real picture, drawn by the browser. */
const draw = async (page: Page, color: string) => {
  const url = await page.evaluate((color) => {
    const canvas = Object.assign(document.createElement('canvas'), { width: 320, height: 200 })
    const pen = canvas.getContext('2d')!
    pen.fillStyle = color
    pen.fillRect(0, 0, 320, 200)
    pen.fillStyle = '#fff'
    pen.fillRect(40, 40, 160, 24)
    pen.fillRect(40, 84, 240, 12)
    pen.fillRect(40, 108, 200, 12)
    return canvas.toDataURL('image/png')
  }, color)
  return Buffer.from(url.split(',')[1], 'base64')
}
const choose = async (page: Page, ...files: { name: string; mimeType: string; buffer: Buffer }[]) => {
  const chooser = page.waitForEvent('filechooser')
  await open(page).getByRole('button', { name: 'Add file' }).click()
  await (await chooser).setFiles(files)
}
const txt = (name: string, size = 3) => ({ name, mimeType: 'text/plain', buffer: Buffer.alloc(size, 'x') })
const transfer = (page: Page, name: string, type: string) =>
  page.evaluateHandle(
    ([name, type]) => {
      const data = new DataTransfer()
      data.items.add(new File(['data'], name, { type }))
      return data
    },
    [name, type],
  )
const start = async (page: Page, body: string) => {
  write('menu/menu.md', task(body))
  await page.locator('.task-name', { hasText: 'Menu' }).click()
  await expect(description(page)).toContainText(/^\w+/.exec(body)![0])
}

test.beforeEach(async ({ page }) => {
  polvo = await startPolvo(4288, 20)
  folder = `${polvo.home}/Polvo/My space/tasks`
  await signIn(page, polvo)
  await skipOnboarding(page)
  await openTasks(page)
})
test.afterEach(async () => {
  await polvo?.stop()
})

test('a file that is chosen is linked at the end, and opens', async ({ page }) => {
  await start(page, 'The menu is wrong.')
  await choose(page, txt('Notes (v2) #1 50% [é] 🎉.txt'), { name: 'after.png', mimeType: 'image/png', buffer: await draw(page, '#b4552d') })
  await expect(pictures(page)).toHaveCount(1)
  await expect(strip(page)).toHaveCount(1)
  const [name] = readdirSync(`${folder}/menu/files`).filter((name) => name.endsWith('.txt'))
  await expect.poll(() => read('menu/menu.md')).toBe(task(`The menu is wrong.\n\n- [${name}](files/${name})\n- [after.png](files/after.png)`))
  await page.setViewportSize({ width: 1280, height: 800 })
  await shots(page, 'task-files')

  await pictures(page).click()
  const picture = page.getByRole('dialog').getByRole('img', { name: 'after.png' })
  await expect.poll(() => picture.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(320)
  await page.keyboard.press('Escape')
  await strip(page).getByRole('button', { name }).click()
  await expect(page.getByText('xxx', { exact: true })).toBeVisible()
})

test('a pasted picture goes where the caret is', async ({ page }) => {
  await start(page, 'Before after')
  await description(page).click()
  await description(page).evaluate(
    (box) =>
      new Promise((heard) => {
        // The editor learns of the caret by this event, which can come later than the paste.
        document.addEventListener('selectionchange', heard, { once: true })
        getSelection()!.collapse(box.querySelector('p')!.firstChild, 'Before'.length)
      }),
  )
  let answer = () => {}
  const held = new Promise<void>((resolve) => (answer = resolve))
  await page.route('**/tasks/menu/files?*', async (route) => {
    await held
    await route.continue()
  })
  await description(page).evaluate((box) => {
    const clipboardData = new DataTransfer()
    clipboardData.items.add(new File(['png'], 'image.png', { type: 'image/png' }))
    box.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true }))
  })
  await expect(strip(page)).toHaveText(['image.pngAdding…'])
  // Typing goes on meanwhile.
  await page.keyboard.type(' and')
  answer()
  await expect.poll(() => read('menu/menu.md')).toBe(task('Before [image.png](files/image.png) and after'))
  await page.keyboard.type(' long')
  await expect.poll(() => read('menu/menu.md')).toBe(task('Before [image.png](files/image.png) and long after'))
})

test('a dropped file reaches the task, and not the editor or the page', async ({ page }) => {
  await start(page, 'Text')
  const data = await transfer(page, 'plan.pdf', 'application/pdf')
  await description(page).dispatchEvent('dragenter', { dataTransfer: data })
  await expect(open(page).getByText('Drop to add to this task')).toBeVisible()
  await shots(page, 'task-files-drop')
  await description(page).dispatchEvent('drop', { dataTransfer: data })
  await expect(open(page).getByText('Drop to add to this task')).toHaveCount(0)
  await expect(strip(page)).toHaveText(['plan.pdf'])
  await expect.poll(() => read('menu/menu.md')).toBe(task('Text\n\n- [plan.pdf](files/plan.pdf)'))
  expect(readdirSync(`${folder}/menu/files`)).toEqual(['plan.pdf'])
})

test('a file that cannot be added says so, and what was typed stays', async ({ page }) => {
  await start(page, 'Text')
  const alert = open(page).getByRole('alert')
  await choose(page, txt('film.mov', (25 << 20) + 1))
  await expect(alert).toHaveText('film.mov was not added. It is larger than 25 MB.')
  await alert.getByRole('button', { name: 'Dismiss' }).click()
  await expect(alert).toHaveCount(0)

  await page.route('**/tasks/menu/files?*', (route) => route.abort())
  await description(page).getByText('Text').click({ position: { x: 28, y: 8 } })
  await page.keyboard.press('End')
  await page.keyboard.type(' more')
  await choose(page, txt('a.txt'))
  await expect(alert).toContainText('a.txt was not added. Polvo cannot be reached.')
  await expect(description(page)).toHaveText('Text more')
  await shots(page, 'task-files-failed')
  expect(existsSync(`${folder}/menu/files`)).toBe(false)
  await page.unroute('**/tasks/menu/files?*')
  await alert.getByRole('button', { name: 'Try again' }).click()
  await expect(alert).toHaveCount(0)
  await expect.poll(() => read('menu/menu.md')).toBe(task('Text more [a.txt](files/a.txt)'))
})

test('a failure stays while other files are added, until it is tried again', async ({ page }) => {
  await start(page, 'Text')
  const alert = open(page).getByRole('alert')
  await page.route('**/files?name=a.txt', (route) => route.abort())
  await choose(page, txt('a.txt'), txt('film.mov', (25 << 20) + 1))
  await expect(alert).toContainText('film.mov')
  await choose(page, txt('b.txt'))
  await expect.poll(() => read('menu/menu.md')).toBe(task('Text\n\n- [b.txt](files/b.txt)'))
  await expect(alert).toContainText('a.txt was not added.')
  await page.unroute('**/files?name=a.txt')
  await alert.getByRole('button', { name: 'Try again' }).click()
  await expect(alert).toHaveText('film.mov was not added. It is larger than 25 MB.')
  expect(readdirSync(`${folder}/menu/files`).sort()).toEqual(['a.txt', 'b.txt'])
})

test('a file dropped beside the task does not open in the browser', async ({ page }) => {
  await start(page, 'Text')
  await page.setViewportSize({ width: 1280, height: 800 })
  const data = await transfer(page, 'plan.pdf', 'application/pdf')
  const taken = (name: string) =>
    page.locator('.task-board').evaluate(
      (board, { name, data }) => !board.dispatchEvent(new DragEvent(name, { dataTransfer: data, bubbles: true, cancelable: true })),
      { name, data },
    )
  expect(await taken('dragover')).toBe(true)
  expect(await taken('drop')).toBe(true)
  expect(existsSync(`${folder}/menu/files`)).toBe(false)
})

test('the task shows what agents leave in its folder, web pages and missing files', async ({ page }) => {
  write('menu/research.md', '# Research\n')
  write('menu/files/page.html', '<script>document.title = "ran"</script>')
  write('menu/chart.png', await draw(page, '#2d6fb4'))
  await start(page, 'See [the shop](https://example.com/shop) and [the old plan](files/old.pdf).')
  await expect(strip(page)).toHaveText(['the shop', 'old.pdfMissing', 'page.html', 'research.md'])
  await expect(pictures(page)).toHaveAccessibleName('Open chart.png')
  await page.setViewportSize({ width: 1280, height: 800 })
  await shots(page, 'task-files-agent')
  await strip(page).getByRole('button', { name: 'research.md' }).click()
  await expect(page.getByRole('heading', { name: 'Research' })).toBeVisible()
})

test('a file of the space is linked from a list, by keyboard', async ({ page }) => {
  write('../wiki/Opening hours.md', '# Opening hours\n')
  await start(page, 'Text')
  await open(page).getByRole('button', { name: 'Link a file' }).focus()
  await page.keyboard.press('Enter')
  await page.keyboard.type('opening')
  await expect(page.getByRole('option')).toHaveCount(1)
  await page.keyboard.press('Enter')
  await expect.poll(() => read('menu/menu.md')).toBe(task('Text\n\n- [Opening hours.md](../../wiki/Opening%20hours.md)'))
  await description(page).getByText('Opening hours.md').click()
  await expect(page.getByRole('heading', { name: 'Opening hours' })).toBeVisible()
})

test('a chat about the task starts with a draft that is not sent', async ({ page }) => {
  await start(page, 'Text')
  await open(page).getByRole('button', { name: 'Start chat' }).click()
  const field = page.getByRole('textbox', { name: 'Message Polvo' })
  const draft = 'Work on the task /workspace/tasks/menu/menu.md'
  await expect(field).toHaveValue(draft)
  await expect(field).toBeFocused()
  await expect(page.locator('.pv-content-bubble')).toHaveCount(0)
  await shots(page, 'task-chat')

  // A second one leaves the first draft alone.
  await field.fill('Mine')
  await openTasks(page)
  await open(page).getByRole('button', { name: 'Start chat' }).click()
  await expect(field.filter({ visible: true }).last()).toHaveValue(draft)
})

test('with several agents, a menu asks which one', async ({ page }) => {
  const { spaces } = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
  const added = await page.request.post(`${polvo.url}/api/v1/spaces/${spaces[0].id}/agents`, {
    headers: { Origin: polvo.url },
    data: { name: 'Nuva', role: 'Writes the news' },
  })
  expect(added.ok()).toBe(true)
  await page.reload()
  await openTasks(page)
  await start(page, 'Text')
  await open(page).getByRole('button', { name: 'Start chat' }).click()
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.getByRole('button', { name: 'Nuva', exact: true }).last().click()
  await expect(page.getByRole('textbox', { name: 'Message Nuva' })).toHaveValue('Work on the task /workspace/tasks/menu/menu.md')
})

test.describe('on a phone', () => {
  test.use({ hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 } })

  test('a file is added and linked with a finger', async ({ page }) => {
    await start(page, 'The menu is wrong.')
    await choose(page, { name: 'photo.png', mimeType: 'image/png', buffer: await draw(page, '#3c7a4e') })
    await expect.poll(() => read('menu/menu.md')).toBe(task('The menu is wrong.\n\n- [photo.png](files/photo.png)'))
    for (const name of ['Add file', 'Link a file', 'Start chat'])
      expect((await open(page).getByRole('button', { name }).boundingBox())!.height, name).toBeGreaterThanOrEqual(44)
    await shots(page, 'task-files-phone')
  })

  test('a long name of a file fits on the screen', async ({ page }) => {
    const long = `${'a-very-long-name-of-a-screenshot_'.repeat(3)}.txt`
    write(`menu/files/${long}`, 'x')
    await start(page, `See [it](files/${long}) and [gone](files/gone-${long}).`)
    await expect(strip(page)).toHaveCount(2)
    await page.route('**/tasks/menu/files?*', (route) => route.abort())
    await choose(page, txt(long))
    await expect(open(page).getByRole('alert')).toBeVisible()
    const wide = await open(page).locator('.task-files, .task-files *').evaluateAll((all) =>
      all.filter((one) => one.getBoundingClientRect().right > innerWidth && !one.closest('.pv-chip')).map((one) => one.className),
    )
    expect(wide).toEqual([])
    expect(await open(page).locator('.pv-content-scroll').evaluate((area) => area.scrollWidth - area.clientWidth)).toBe(0)
    await shots(page, 'task-files-long-name')
  })
})
