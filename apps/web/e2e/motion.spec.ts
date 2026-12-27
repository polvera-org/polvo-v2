import { expect, test, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true })
const pane = (page: Page) => page.locator('.pw-pane')
/** The properties that started to slide on what matches `selector` since the page loaded or was asked last. */
const slid = (page: Page, selector: string) =>
  page.evaluate((s) => {
    const seen = window.slides.filter(({ target }) => target.matches(s)).map(({ property }) => property)
    window.slides = []
    return seen
  }, selector)
const width = (page: Page, selector: string) =>
  page.locator(selector).first().evaluate((el) => el.getBoundingClientRect().width)
const settled = (page: Page) =>
  expect
    .poll(() => page.evaluate(() => document.getAnimations().every((a) => a.playState !== 'running')))
    .toBe(true)
async function splitRight(page: Page) {
  await button(page, 'Tab actions and groups').click()
  await page.getByRole('menuitem', { name: 'Split right' }).click()
}

declare global {
  interface Window {
    slides: { target: Element; property: string }[]
  }
}

test.describe.serial('Sidebars and panes slide', () => {
  let polvo: Polvo
  let page: Page

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4247, 40, '--dev-space', 's1')
    page = await (
      await browser.newContext({ viewport: { width: 1440, height: 900 }, reducedMotion: 'no-preference' })
    ).newPage()
    await page.addInitScript(() => {
      window.slides = []
      document.addEventListener('transitionrun', (e) =>
        window.slides.push({ target: e.target as Element, property: e.propertyName }),
      )
    })
    await signIn(page, polvo)
    await expect(page.getByRole('region', { name: 'Chat with Polvo' })).toBeVisible({ timeout: 10_000 })
  })

  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  for (const [name, sidebar] of [
    ['files', 'aside.explorer'],
    ['agents', 'aside.roster'],
  ]) {
    test(`the ${name} sidebar slides out and back, and the workspace makes room`, async () => {
      const before = await width(page, '.pw-stage')
      await slid(page, sidebar)
      await button(page, `Hide ${name}`).click()
      await expect(button(page, `Show ${name}`)).toBeFocused()
      await expect.poll(() => slid(page, sidebar)).toContain('--shut')
      await expect(page.locator(sidebar)).toBeHidden()
      await expect(page.locator(sidebar)).toHaveAttribute('inert', '')
      await expect.poll(() => width(page, '.pw-stage')).toBeGreaterThan(before + 150)

      await button(page, `Show ${name}`).click()
      await expect.poll(() => slid(page, sidebar)).toContain('--shut')
      await button(page, `Hide ${name}`).click()
      await expect(page.locator(sidebar)).toBeHidden()
      await button(page, `Show ${name}`).click()
      await expect.poll(() => width(page, '.pw-stage')).toBe(before)
    })
  }

  test('a closed sidebar stays out of sight while the window grows', async () => {
    await button(page, 'Hide files').click()
    await settled(page)
    await page.setViewportSize({ width: 1000, height: 900 })
    await settled(page)
    const gap = page.evaluate(async () => {
      const stage = document.querySelector('.pw-stage')!
      let most = 0
      for (const end = performance.now() + 800; performance.now() < end; ) {
        await new Promise(requestAnimationFrame)
        most = Math.max(most, innerWidth - stage.getBoundingClientRect().right)
      }
      return most
    })
    await page.setViewportSize({ width: 1440, height: 900 })
    expect(await gap).toBeLessThan(1)
    await button(page, 'Show files').click()
    await settled(page)
  })

  test('on a phone, the icons of the menu and Files are in the middle of their buttons', async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    await settled(page)
    for (const name of ['Show agents', 'Show files']) {
      const off = await button(page, name).evaluate((el) => {
        const [outer, icon] = [el, el.querySelector('svg')!].map((e) => e.getBoundingClientRect())
        return Math.abs(outer.left + outer.width / 2 - icon.left - icon.width / 2)
      })
      expect(off).toBeLessThan(1)
    }
    await page.setViewportSize({ width: 1440, height: 900 })
    await settled(page)
  })

  test('a second click halfway turns a sidebar around from where it is', async () => {
    const places = await page.evaluate(async () => {
      const press = (name: string) =>
        document.querySelector<HTMLElement>(`button[aria-label="${name}"]`)!.click()
      const left = () => document.querySelector('aside.explorer')!.getBoundingClientRect().left
      const frame = () => new Promise(requestAnimationFrame)
      const open = left()
      press('Hide files')
      while (left() < open + 60) await frame()
      const turned = left()
      press('Show files')
      await frame()
      return { open, turned, next: left() }
    })
    expect(places.next).toBeGreaterThan(places.open)
    expect(places.next).toBeLessThanOrEqual(places.turned + 1)
    await expect(button(page, 'Hide files')).toBeVisible()
    await expect.poll(() => width(page, 'aside.explorer')).toBe(244)
    await settled(page)
  })

  test('a new pane is uncovered by the one that makes room, which stays the same element', async () => {
    const full = await width(page, '.pw-stage')
    await pane(page).evaluate((el) => el.setAttribute('data-first', ''))
    await slid(page, '.pw-pane')
    await splitRight(page)
    await expect(pane(page)).toHaveCount(2)
    await expect.poll(() => slid(page, '.pw-pane')).toEqual(['width'])
    const [first, second] = await pane(page).evaluateAll((panes) => panes.map((el) => getComputedStyle(el).zIndex))
    expect(Number(second)).toBeLessThan(Number(first))
    await expect(pane(page).first()).toHaveAttribute('data-first', '')
    await expect.poll(() => width(page, '.pw-pane')).toBe(full / 2)

    // One more, beside the new one: each lies under the panes that were there before it.
    await splitRight(page)
    await expect(pane(page)).toHaveCount(3)
    const layers = await pane(page).evaluateAll((panes) => panes.map((el) => Number(getComputedStyle(el).zIndex)))
    expect(layers).toEqual([...layers].sort((a, b) => b - a))
    expect(new Set(layers).size).toBe(3)

    await button(page, 'Close pane').last().click()
    await button(page, 'Close pane').last().click()
    await expect(pane(page)).toHaveCount(1)
    await expect(pane(page)).toHaveAttribute('data-first', '')
    await expect.poll(() => width(page, '.pw-pane')).toBe(full)
  })

  test('a chat at its newest message stays there while its pane changes size', async () => {
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat
      .getByRole('textbox', { name: 'Message Polvo' })
      .fill('A long line that wraps to more lines when the pane gets narrow. '.repeat(80))
    await slid(page, '.pv-content-user')
    await chat.getByRole('button', { name: 'Send message' }).click()
    await expect.poll(() => slid(page, '.pv-content-user')).toContain('opacity')
    await expect(chat.getByText(/Scripted reply complete/)).toBeVisible({ timeout: 10_000 })
    const below = () =>
      chat.getByRole('log').evaluate((log) => {
        let box: Element = log
        while (getComputedStyle(box).overflowY !== 'auto') box = box.parentElement!
        return { hidden: box.scrollHeight - box.clientHeight, below: Math.round(box.scrollHeight - box.scrollTop - box.clientHeight) }
      })
    expect((await below()).hidden).toBeGreaterThan(200)
    for (const change of [
      () => splitRight(page),
      () => button(page, 'Hide files').click(),
      () => button(page, 'Show files').click(),
      () => button(page, 'Close pane').last().click(),
    ]) {
      await change()
      await settled(page)
      expect((await below()).below).toBeLessThan(2)
    }
  })

  test('a dragged divider stays under the pointer', async () => {
    await splitRight(page)
    await settled(page)
    const divider = (await page.getByRole('separator', { name: 'Resize panes' }).boundingBox())!
    const start = (await page.locator('.pw-stage').boundingBox())!.x
    await page.mouse.move(divider.x + 3.5, 400)
    await page.mouse.down()
    for (const x of [divider.x - 80, divider.x + 60]) {
      await page.mouse.move(x, 400)
      expect(Math.abs((await width(page, '.pw-pane')) - (x - start))).toBeLessThan(1)
    }
    await page.mouse.up()
    await expect(page.locator('.pw-stage')).not.toHaveAttribute('data-resizing')
  })

  test('nothing slides on a reload, on another tab or on the way back from another page', async () => {
    const parts = '.sidebar, .nav, .drawer-backdrop, .pw-pane, .pw-head, .pw-divider, .pw-edge'
    await button(page, 'Hide files').click()
    await settled(page)
    await page.reload()
    await expect(pane(page)).toHaveCount(2)
    await expect(page.getByText(/Scripted reply complete/)).toBeVisible()
    await settled(page)
    expect(await slid(page, `${parts}, .pv-content-user, .pv-content-agent-message`)).toEqual([])

    await page.getByRole('button', { name: 'Actions for Polvo' }).click()
    await button(page, 'Create new chat').click()
    await expect(pane(page)).toHaveCount(1)
    await page.getByRole('tab').first().click()
    await expect(pane(page)).toHaveCount(2)
    for (const name of ['Settings', 'Workspace']) await button(page, name).click()
    await expect(pane(page)).toHaveCount(2)
    await settled(page)
    expect(await slid(page, parts)).toEqual([])
  })
})
