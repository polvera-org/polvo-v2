import { expect, test, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

test.use({
  hasTouch: true,
  isMobile: true,
  viewport: { width: 390, height: 844 },
  contextOptions: { reducedMotion: 'no-preference' },
})

let polvo: Polvo
test.beforeEach(async ({ page }) => {
  polvo = await startPolvo(4283, 20, '--dev-space', 's1')
  await signIn(page, polvo)
  await expect(page.getByRole('textbox', { name: 'Message Polvo' })).toBeVisible()
})
test.afterEach(async () => {
  await polvo?.stop()
})

type Point = [x: number, y: number]

/** A finger, as the browser itself gets it: scrolling and its limits are real. */
async function finger(page: Page) {
  const cdp = await page.context().newCDPSession(page)
  const send = (type: 'touchStart' | 'touchMove' | 'touchEnd', points: Point[]) =>
    cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) })
  let at: Point = [0, 0]
  return {
    down: (...points: Point[]) => {
      at = points[0]
      return send('touchStart', points)
    },
    async to(x: number, y = at[1], steps = 8) {
      const [fromX, fromY] = at
      for (let i = 1; i <= steps; i++) {
        at = [fromX + ((x - fromX) * i) / steps, fromY + ((y - fromY) * i) / steps]
        await send('touchMove', [at])
        await page.waitForTimeout(8)
      }
    },
    up: () => send('touchEnd', []),
  }
}
/** A swipe that rests before it lifts, so where it ends decides, and nothing that scrolled goes on by itself. */
async function swipe(page: Page, from: Point, to: Point) {
  const touch = await finger(page)
  await touch.down(from)
  await touch.to(...to)
  await page.waitForTimeout(150)
  await touch.up()
}

const MENU = '.nav'
const FILES = '.explorer'
const expectOpen = (page: Page, drawer: string) => expect(page.locator(drawer)).not.toHaveAttribute('inert')
const place = (page: Page, selector: string) =>
  page.locator(selector).evaluate((el) => {
    const { left, width } = el.getBoundingClientRect()
    return { left, width }
  })
/** Nothing opened, and nothing is left of the touch. */
async function expectShut(page: Page) {
  for (const drawer of [MENU, FILES, '.drawer-backdrop']) {
    await expect(page.locator(drawer)).toHaveAttribute('inert', '')
    await expect(page.locator(drawer)).toBeHidden()
    expect(await page.locator(drawer).evaluate((el) => (el as HTMLElement).style.transform)).toBe('')
  }
}

test('a swipe right opens the menu, and a swipe back closes it', async ({ page }) => {
  await swipe(page, [60, 400], [330, 410])
  await expectOpen(page, MENU)
  await expect(page.locator(MENU).getByRole('button', { name: 'Workspace' })).toBeFocused()
  await expect.poll(async () => (await place(page, MENU)).left).toBe(0)

  await swipe(page, [330, 400], [60, 410])
  await expectShut(page)
  await page.getByRole('textbox', { name: 'Message Polvo' }).tap()
  await expect(page.getByRole('textbox', { name: 'Message Polvo' })).toBeFocused()
})

test('a swipe in from the right edge opens Files, and a swipe back closes it', async ({ page }) => {
  await swipe(page, [250, 400], [60, 400])
  await expectShut(page)

  // The keyboard would stay in front of the files.
  await page.getByRole('textbox', { name: 'Message Polvo' }).tap()
  await swipe(page, [380, 300], [120, 300])
  await expectOpen(page, FILES)
  await expect(page.getByRole('textbox', { name: 'Message Polvo' })).not.toBeFocused()

  await swipe(page, [110, 400], [370, 400])
  await expectShut(page)
})

test('a drawer stays under the finger, and goes back or on when it lifts', async ({ page }) => {
  for (const { drawer, from, out } of [
    { drawer: MENU, from: 60, out: -1 },
    { drawer: FILES, from: 385, out: 1 },
  ]) {
    const { left: closed, width } = await place(page, drawer)
    const touch = await finger(page)
    await touch.down([from, 400])
    await touch.to(from - out * 20, 400, 1)
    // Out, back and out again. The first 20px say which way it goes.
    for (const way of [40, 150, 90, 130]) {
      await touch.to(from - out * (20 + way))
      expect(Math.abs((await place(page, drawer)).left - (closed - out * way))).toBeLessThan(1.5)
      const shown = await page.locator('.drawer-backdrop').evaluate((el) => Number(getComputedStyle(el).opacity))
      expect(Math.abs(shown - way / width)).toBeLessThan(0.02)
    }
    // Less than half of the way, and at rest.
    await page.waitForTimeout(150)
    await touch.up()
    await expectShut(page)

    await swipe(page, [from, 400], [from - out * (width / 2 + 40), 400])
    await expectOpen(page, drawer)
    await expect.poll(async () => (await place(page, drawer)).left).toBeCloseTo(closed - out * width, 0)
    await page.keyboard.press('Escape')
    await expectShut(page)
  }
})

test('a flick opens and closes the menu, however short', async ({ page }) => {
  const cdp = await page.context().newCDPSession(page)
  for (const [from, way] of [
    [60, 1],
    [330, -1],
  ]) {
    // Not one by one: the answer to each takes longer than a flick has.
    const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', ...x: number[]) =>
      cdp.send('Input.dispatchTouchEvent', { type, touchPoints: x.map((x) => ({ x, y: 400 })) })
    await Promise.all([
      touch('touchStart', from),
      touch('touchMove', from + way * 30),
      touch('touchMove', from + way * 60),
      touch('touchMove', from + way * 90),
      touch('touchEnd'),
    ])
    if (way > 0) await expectOpen(page, MENU)
    else await expectShut(page)
  }
})

test('a finger catches a drawer that is still sliding', async ({ page }) => {
  await page.addStyleTag({ content: ':root { --slide-time: 2s !important; }' })
  await page.getByRole('button', { name: 'Open menu' }).tap()
  const touch = await finger(page)
  await touch.down([250, 400])
  await touch.to(230, 400, 1)
  const { left } = await place(page, MENU)
  expect(left).toBeLessThan(0)
  await page.waitForTimeout(100)
  expect((await place(page, MENU)).left).toBe(left)
  await touch.up()
})

test('a drawer does not hang when what the finger touched leaves the page', async ({ page }) => {
  await page.evaluate(() => document.elementFromPoint(60, 400)!.setAttribute('data-touched', ''))
  const touch = await finger(page)
  await touch.down([60, 400])
  await touch.to(150)
  await page.locator('[data-touched]').evaluate((el) => (el.outerHTML = '<p>The answer</p>'))
  await touch.to(330)
  await page.waitForTimeout(150)
  await touch.up()
  await expectOpen(page, MENU)
  await expect.poll(async () => (await place(page, MENU)).left).toBe(0)
})

test('a diagonal, a short or an undecided movement and a second finger open nothing', async ({ page }) => {
  await swipe(page, [100, 300], [250, 450])
  await expectShut(page)
  await swipe(page, [100, 300], [140, 300])
  await expectShut(page)

  const back = await finger(page)
  await back.down([60, 400])
  await back.to(330)
  await back.to(250)
  await back.up()
  await expectShut(page)

  const two = await finger(page)
  await two.down([100, 300])
  await two.to(300)
  await two.down([300, 300], [200, 500])
  await two.up()
  await expectShut(page)
})

test('what scrolls goes on scrolling, and opens nothing', async ({ page }) => {
  const chat = page.getByRole('region', { name: 'Chat with Polvo' })
  const wide = 'a wide line of code '.repeat(20)
  const text = `Look:\n\n\`\`\`\n${wide}\n\`\`\`\n\n| a | b |\n|---|---|\n| ${'a_wide_cell'.repeat(9)} | b |\n\n${'More text.\n\n'.repeat(40)}`
  await chat.getByRole('textbox').fill(text)
  await chat.getByRole('button', { name: 'Send message' }).click()
  await expect(chat.getByText('Scripted reply complete')).toBeVisible()
  await chat.getByRole('textbox').blur()
  // The pages' bar comes back a moment later and makes the chat smaller: only then is anything measured.
  await expect(page.getByRole('navigation', { name: 'Pages' })).toBeVisible()

  const scrolled = await chat.locator('pre, table').evaluateAll((all) =>
    all.map((el, i) => {
      let box: Element = el
      while (!/auto|scroll/.test(getComputedStyle(box).overflowX)) box = box.parentElement!
      box.setAttribute('data-wide', String(i))
      return box.scrollWidth > box.clientWidth
    }),
  )
  expect(scrolled.length).toBeGreaterThan(1)
  for (const i of [0, 1]) {
    const box = page.locator(`[data-wide="${i}"]`)
    await box.scrollIntoViewIfNeeded()
    const { x, y, width, height } = (await box.boundingBox())!
    const middle = y + height / 2
    const left = () => box.evaluate((el) => el.scrollLeft)
    await swipe(page, [x + width - 10, middle], [x + 60, middle])
    await expect.poll(left).toBeGreaterThan(50)
    await expectShut(page)
    await swipe(page, [x + 40, middle], [x + 200, middle])
    await swipe(page, [x + 40, middle], [x + 200, middle])
    await expectShut(page)
  }

  // Up and down, and only then sideways.
  const scroll = chat.locator('.pv-content-scroll')
  const top = () => scroll.evaluate((el) => el.scrollTop)
  await scroll.evaluate((el) => (el.scrollTop = 300))
  const before = await top()
  const touch = await finger(page)
  await touch.down([100, 600])
  await touch.to(105, 500)
  await touch.to(330, 480)
  await touch.up()
  await expect.poll(top).toBeGreaterThan(before + 50)
  await expectShut(page)
})

test('a selection and the text that is being written keep the finger', async ({ page }) => {
  const box = page.getByRole('textbox', { name: 'Message Polvo' })
  await box.fill('A draft')
  await box.tap()
  const { x, y } = (await box.boundingBox())!
  await swipe(page, [x + 20, y + 15], [x + 220, y + 15])
  await expectShut(page)
  await expect(box).toBeFocused()

  // Beside it a swipe works, and the keyboard is back after it.
  await swipe(page, [60, 200], [330, 200])
  await expectOpen(page, MENU)
  await swipe(page, [330, 200], [60, 200])
  await expectShut(page)
  await expect(box).toBeFocused()

  await box.blur()
  await page.evaluate(() => getSelection()!.selectAllChildren(document.querySelector('.app-body')!))
  await swipe(page, [60, 200], [330, 200])
  await expectShut(page)
})

test('a swipe on the open menu of a tab moves no drawer', async ({ page }) => {
  await page.getByRole('button', { name: 'Tab actions and groups' }).tap()
  const menu = page.getByRole('menu')
  const { x, y } = (await menu.boundingBox())!
  await swipe(page, [x + 10, y + 20], [x + 210, y + 20])
  await expectShut(page)
  await expect(menu).toBeVisible()
})

test('the other pages have the menu, and no Files', async ({ page }) => {
  for (const name of ['Wiki', 'Overview', 'Settings']) {
    await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name }).tap()
    await swipe(page, [385, 500], [100, 500])
    await expectShut(page)
    await swipe(page, [60, 500], [330, 500])
    await expectOpen(page, MENU)
    await swipe(page, [330, 500], [60, 500])
    await expectShut(page)
  }
})

test('with reduced motion a swipe opens the menu, and nothing slides', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  const touch = await finger(page)
  await touch.down([60, 400])
  await touch.to(330)
  await expectShut(page)
  await touch.up()
  await expectOpen(page, MENU)
  expect((await place(page, MENU)).left).toBe(0)
})

test('leaving the message box moves it once at most', async ({ page }) => {
  const box = page.getByRole('textbox', { name: 'Message Polvo' })
  const bar = page.getByRole('navigation', { name: 'Pages' })
  // Without the box's own short animation. The pages' bar waits all the same, if it waits.
  await page.emulateMedia({ reducedMotion: 'reduce' })
  for (const text of ['', 'Typed and left']) {
    await box.fill(text)
    await box.tap()
    await expect(bar).toBeHidden()
    // Every place that the message box has from now on, frame by frame.
    const places = await page.locator('.pv-content-compose').evaluateHandle((form) => {
      const seen = [form.getBoundingClientRect().top]
      const look = () => {
        const { top } = form.getBoundingClientRect()
        if (Math.abs(top - seen.at(-1)!) > 0.5) seen.push(top)
        requestAnimationFrame(look)
      }
      look()
      return seen
    })
    await page.touchscreen.tap(195, 300)
    await expect(bar).toBeVisible()
    // Longer than the bar ever waits.
    await page.waitForTimeout(600)
    const seen = await places.jsonValue()
    expect(seen.length, `places of the box with "${text}": ${seen}`).toBeLessThanOrEqual(2)
  }
})

test('a button under the message box still takes its tap after typing', async ({ page }) => {
  // Filled, not tapped first: a second tap right after one is faster than a person, and finds no :active yet.
  await page.getByRole('textbox', { name: 'Message Polvo' }).fill('A draft')
  await expect(page.getByRole('navigation', { name: 'Pages' })).toBeHidden()
  await page.getByRole('button', { name: 'Connect a model' }).tap()
  await expect(page.getByTestId('credentials-panel')).toBeVisible()
})
