import { readdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { shots, signIn, SIZES, skipOnboarding, startPolvo, useFriendly, type Polvo } from './polvo'

const goTo = (page: Page, name: string) =>
  page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name, exact: true }).click()
const inTree = (page: Page, path: string) => page.locator(`.tree-open[title="${path}"]`)
const graph = (page: Page) => page.getByRole('region', { name: 'Graph' })
const note = (page: Page) => page.getByRole('region', { name: 'Note' })
const drawn = (page: Page) => page.locator('.wiki-graph')

test.describe.serial('Wiki page', () => {
  let polvo: Polvo
  let page: Page
  let spaceId = ''

  /** Writes a note through the API, as an agent would. */
  async function write(path: string, text: string) {
    const res = await page.request.post(`${polvo.url}/api/v1/spaces/${spaceId}/file`, {
      headers: { Origin: polvo.url },
      data: { root: 'wiki', path, text },
    })
    expect(res.ok(), await res.text()).toBe(true)
  }

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4235, 40)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
    await skipOnboarding(page)
    await useFriendly(page)
    const spaces = await (await page.request.get(`${polvo.url}/api/v1/spaces`)).json()
    spaceId = spaces.spaces[0].id
    await goTo(page, 'Wiki')
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('a wiki with no notes says how to start, and the first note is made here', async () => {
    const wiki = join(polvo.home, 'Polvo', 'My space', 'wiki')
    for (const name of readdirSync(wiki)) rmSync(join(wiki, name), { recursive: true })
    await expect(page.getByText('Your wiki is just getting started')).toBeVisible()
    await page.getByRole('button', { name: 'Write your first note' }).click()
    await page.keyboard.type('Pricing')
    await page.keyboard.press('Enter')
    await expect(note(page)).toContainText('wiki/Pricing.md')
    await expect(inTree(page, 'wiki/Pricing.md')).toBeVisible()
    await expect(drawn(page)).toHaveAttribute('data-nodes', '1')

    await note(page).getByRole('button', { name: 'Close note' }).click()
    await expect(note(page)).toHaveCount(0)
    await expect(page.getByText('Your wiki is just getting started')).toBeVisible()
  })

  test('notes that an agent writes appear in the tree and the graph without a reload', async () => {
    await write('Plans.md', '# Plans\n\nSee [[Pricing]] and [[Rivals]].\n')
    await write('team/People.md', '# People\n\nThey made the [[Plans]].\n')
    await expect(inTree(page, 'wiki/Plans.md')).toBeVisible()
    await expect(drawn(page)).toHaveAttribute('data-nodes', '4')
    await expect(drawn(page)).toHaveAttribute('data-links', '3')
    await expect(graph(page)).toContainText('3 notes · 3 links · 1 missing')
    // The tree holds the wiki and nothing else.
    await expect(page.locator('.tree-open')).toHaveText(['team', 'Plans.md', 'Pricing.md'])
  })

  test('the open note can be made wider, and the graph gives the room', async () => {
    await inTree(page, 'wiki/Plans.md').click()
    const wide = async (part: Locator) => (await part.boundingBox())!.width
    const [noteWidth, graphWidth] = [await wide(note(page)), await wide(graph(page))]
    const { x } = (await page.getByRole('separator', { name: 'Resize open note' }).boundingBox())!
    await page.mouse.move(x + 3, 400)
    await page.mouse.down()
    await page.mouse.move(x + 43, 400)
    await page.mouse.up()
    expect(await wide(note(page))).toBe(noteWidth - 40)
    expect(await wide(graph(page))).toBe(graphWidth + 40)
    await page.getByRole('separator', { name: 'Resize open note' }).dblclick()
    expect(await wide(note(page))).toBe(noteWidth)
  })

  test('the tree unfolds to a note that was opened from a link', async () => {
    await inTree(page, 'wiki/Plans.md').click()
    await expect(inTree(page, 'wiki/team/People.md')).toHaveCount(0)
    await note(page)
      .getByRole('button', { name: /People/ })
      .first()
      .click()
    await expect(note(page)).toContainText('wiki/team/People.md')
    await expect(inTree(page, 'wiki/team/People.md')).toBeVisible()
  })

  test('a dot opens its note beside the graph', async () => {
    await note(page).getByRole('button', { name: 'Close note' }).click()
    await expect(note(page)).toHaveCount(0)
    const canvas = drawn(page).locator('canvas')
    const box = (await canvas.boundingBox())!
    // The dots settle where they like, so look for one around the middle.
    for (let i = 0; i < 900; i++) {
      const x = box.x + box.width / 2 + ((i % 30) - 15) * 12
      const y = box.y + box.height / 2 + (Math.floor(i / 30) - 15) * 12
      await page.mouse.move(x, y)
      await page.evaluate(() => new Promise(requestAnimationFrame))
      if ((await canvas.evaluate((el) => el.style.cursor)) !== 'pointer') continue
      await page.mouse.click(x, y)
      break
    }
    await expect(note(page)).toBeVisible()
    await expect(drawn(page)).toHaveAttribute('data-current', /./)
    await expect(graph(page)).toBeVisible()
  })

  test('a note opens from the tree, saves, and its links open in the same place', async () => {
    await inTree(page, 'wiki/Plans.md').click()
    await expect(drawn(page)).toHaveAttribute('data-current', 'wiki/Plans.md')
    await shots(page, 'wiki-note')
    await note(page).getByRole('button', { name: 'Edit', exact: true }).click()
    await note(page)
      .getByLabel(/^Edit /)
      .focus()
    await page.keyboard.press('ControlOrMeta+End')
    await page.keyboard.type('Then [[Costs]].')
    await note(page).getByRole('button', { name: 'Save' }).click()
    await expect(graph(page)).toContainText('2 missing')

    await note(page)
      .getByTestId('wiki-backlinks')
      .getByRole('button', { name: 'Pricing', exact: true })
      .click()
    await expect(drawn(page)).toHaveAttribute('data-current', 'wiki/Pricing.md')
    await expect(note(page)).toContainText('wiki/Pricing.md')

    await note(page).getByRole('button', { name: 'Open in tab' }).click()
    await expect(page.locator('.pw-tab', { hasText: 'Pricing' })).toBeVisible()
    await goTo(page, 'Wiki')
  })

  test('a link in the text of a note opens the other note, and a missing one is plain text', async () => {
    await inTree(page, 'wiki/Plans.md').click()
    const text = note(page).locator('.pv-content-markdown')
    await expect(text.locator('.note-link-missing', { hasText: 'Rivals' })).toBeVisible()
    await shots(page, 'wiki-note-links')
    await text.getByRole('button', { name: 'Pricing', exact: true }).click()
    await expect(drawn(page)).toHaveAttribute('data-current', 'wiki/Pricing.md')
    await inTree(page, 'wiki/Plans.md').click()
    await write('Rivals.md', '# Rivals\n')
    await expect(text.getByRole('button', { name: 'Rivals', exact: true })).toBeVisible()
    rmSync(join(polvo.home, 'Polvo', 'My space', 'wiki', 'Rivals.md'))
    await expect(text.locator('.note-link-missing', { hasText: 'Rivals' })).toBeVisible()
  })

  test('the graph zooms, and a drag moves the view without opening a note', async () => {
    await note(page).getByRole('button', { name: 'Close note' }).click()
    const canvas = drawn(page).locator('canvas')
    const before = await canvas.screenshot()
    await graph(page).getByRole('button', { name: 'Zoom in' }).click()
    await expect.poll(async () => before.equals(await canvas.screenshot())).toBe(false)
    const box = (await canvas.boundingBox())!
    await page.mouse.move(box.x + 20, box.y + 20)
    await page.mouse.down()
    await page.mouse.move(box.x + 120, box.y + 90, { steps: 5 })
    await page.mouse.up()
    await expect(note(page)).toHaveCount(0)
    await graph(page).getByRole('button', { name: 'Fit to screen' }).click()
    await shots(page, 'wiki-graph')
  })

  test('on a phone the notes, the graph and a note each fill the screen', async () => {
    await page.setViewportSize(SIZES.phone)
    await page.getByRole('button', { name: 'Show graph' }).click()
    await expect(graph(page)).toBeVisible()
    await expect(inTree(page, 'wiki/Plans.md')).toBeHidden()
    await page.getByRole('button', { name: 'Back to notes' }).click()
    await inTree(page, 'wiki/Plans.md').click()
    await expect(note(page)).toBeVisible()
    await expect(graph(page)).toBeHidden()
    await page.getByRole('button', { name: 'Back to notes' }).click()
    await expect(inTree(page, 'wiki/Plans.md')).toBeVisible()
  })
})
