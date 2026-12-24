import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Locator, type Page } from '@playwright/test'
import { PASSWORD, shots, signIn, SIZES, startPolvo, type Polvo } from './polvo'

const REPORT = 'steps: [{ id: report, type: agent_turn, with: { chat: origin } }]\n'

let polvo: Polvo
let spaceId: string

test.describe.configure({ mode: 'serial' })
// A zone with daylight saving time, away from UTC.
test.use({ timezoneId: 'America/New_York', locale: 'en-GB' })
test.beforeAll(async () => {
  polvo = await startPolvo(4311, 40)
})
test.afterAll(async () => polvo?.stop())

async function api(page: Page, method: string, path: string, data?: unknown) {
  const answer = await page.request.fetch(`${polvo.url}/api/v1/spaces${path}`, {
    method,
    headers: { Origin: polvo.url },
    data,
  })
  expect(answer.ok(), await answer.text()).toBe(true)
  return answer.json()
}
const saved = async (page: Page) => (await api(page, 'GET', `/${spaceId}/schedules`)).schedules

async function openPolvo(page: Page) {
  await page.goto(polvo.url)
  const password = page.getByLabel('Password', { exact: true })
  const settings = page.getByRole('button', { name: 'Settings', exact: true })
  await expect(password.or(settings).first()).toBeVisible()
  if (await password.isVisible()) {
    await password.fill(PASSWORD)
    await page.getByRole('button', { name: 'Sign in' }).click()
  }
  await settings.click()
  await page.getByRole('button', { name: 'Extensions', exact: true }).click()
  await page.getByRole('button', { name: /^Polvo/ }).click()
  await expect(page.getByRole('heading', { name: 'Schedules' })).toBeVisible()
}

/** Pictures, and nothing wider than a phone. */
async function look(page: Page, name: string, at: Locator) {
  const size = page.viewportSize()!
  await page.setViewportSize(SIZES.phone)
  const scroll = page.locator('.prefs-scroll')
  expect(await scroll.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0)
  await page.setViewportSize(size)
  await at.evaluate((el) => el.scrollIntoView({ block: 'start' }))
  await shots(page, name)
}

async function choose(page: Page, inside: Locator, label: string, query: string) {
  await inside.getByRole('button', { name: label, exact: true }).click()
  await page.getByRole('combobox', { name: `Search ${label.toLowerCase()}` }).fill(query)
  await page.keyboard.press('Enter')
}

test('the page of Polvo has only what is true for it', async ({ page }) => {
  await signIn(page, polvo)
  spaceId = (await api(page, 'POST', '', { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' })).id
  let failing = true
  await page.route('**/schedules', (route) => (failing ? route.abort() : route.continue()))
  await openPolvo(page)
  await expect(page.getByText('The schedules did not load.')).toBeVisible()
  failing = false
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect(page.getByRole('button', { name: 'Add a schedule' })).toBeVisible()

  await expect(page.getByText('Nothing on this page starts by itself yet.')).toHaveCount(1)
  await expect(page.getByText('This space has no workflow yet.')).toHaveCount(1)
  await expect(page.getByRole('group', { name: 'A task of this space moved to done.' })).toBeVisible()
  expect(await page.locator('.extension-page h3').allTextContents()).toEqual(['Schedules', 'Events'])
  await expect(page.getByText(/webhook|public address|who may start work/i)).toHaveCount(0)
  await expect(page.getByRole('button', { name: /Remove connection|^Save$|^Connect$/ })).toHaveCount(0)
  await look(page, 'empty', page.getByRole('heading', { name: 'Polvo' }))
})

test('the owner adds a schedule and turns a workflow on for it', async ({ page }) => {
  mkdirSync(join(polvo.dataDir, 'my-space/workflows'), { recursive: true })
  writeFileSync(join(polvo.dataDir, 'my-space/workflows/report.yaml'), REPORT)
  await openPolvo(page)
  await page.getByRole('button', { name: 'Add a schedule' }).press('Enter')
  const form = page.getByRole('group', { name: 'New schedule' })
  await expect(form.getByRole('button', { name: 'Monday' })).toBeFocused()
  await expect(form.getByRole('button', { name: 'Choose a time zone' })).toHaveText('America/New York')
  await look(page, 'add', page.getByRole('heading', { name: 'Schedules' }))

  // No day is said at the days, and nothing is sent.
  const days = form.getByRole('group', { name: 'Days' }).getByRole('button')
  for (const day of await days.all()) await day.click()
  await form.getByRole('button', { name: 'Add schedule' }).click()
  await expect(form.getByRole('alert')).toHaveText('Pick at least one day.')
  for (const day of ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday'])
    await form.getByRole('button', { name: day }).click()
  await choose(page, form, 'Choose a time', '7:45')
  await expect(form.getByRole('button', { name: 'Choose a time', exact: true })).toHaveText('07:45')

  // What was chosen stays while the owner is away.
  await page.getByRole('button', { name: 'All extensions' }).click()
  await expect(page.getByText('Schedules, and what happens in this space')).toBeVisible()
  await page.getByRole('button', { name: /^Polvo/ }).click()
  await expect(form.getByRole('button', { name: 'Choose a time', exact: true })).toHaveText('07:45')
  await expect(form.getByRole('button', { name: 'Sunday' })).toHaveAttribute('aria-pressed', 'false')

  await form.getByRole('button', { name: 'Add schedule' }).click()
  const card = page.getByRole('group', { name: 'Monday to Friday at 07:45' })
  await expect(card.getByText('Time zone: America/New York')).toBeVisible()
  await expect(card.getByText(/^Next time: (today|tomorrow|\w{3} \d+ \w{3}) at 07:45$/)).toBeVisible()
  await expect(form).toHaveCount(0)
  await expect(card.getByRole('button', { name: 'Turn on a workflow' })).toBeFocused()
  expect(await saved(page)).toMatchObject([
    { days: ['mon', 'tue', 'wed', 'thu', 'fri'], at: '07:45', zone: 'America/New_York' },
  ])

  await page.keyboard.press('Enter')
  await expect(card.getByText('What it can reach')).toBeVisible()
  await expect(card.getByText('The person who writes it')).toHaveCount(0)
  await look(page, 'review', card)
  await card.getByRole('button', { name: 'Turn on for polvo.schedule-1' }).click()
  await expect(card.getByText('On', { exact: true })).toBeVisible()
  // It is on for the schedule only, and stands once.
  await expect(page.getByText('On', { exact: true })).toHaveCount(1)

  const done = page.getByRole('group', { name: 'A task of this space moved to done.' })
  await done.getByRole('button', { name: 'Turn on a workflow' }).click()
  await done.getByRole('button', { name: 'Turn on for polvo.task-done' }).click()
  await expect(done.getByText('On', { exact: true })).toBeVisible()
  await look(page, 'on', page.getByRole('heading', { name: 'Schedules' }))
})

test('a schedule is changed, and a save without a change sends nothing', async ({ page }) => {
  await openPolvo(page)
  const [before] = await saved(page)
  const card = page.getByRole('group', { name: 'Monday to Friday at 07:45' })
  const menu = card.getByRole('button', { name: /^Change or remove/ })
  const change = async () => {
    await menu.click()
    await page.getByRole('button', { name: 'Change', exact: true }).click()
    await expect(card.getByRole('button', { name: 'Monday', exact: true })).toBeFocused()
  }
  const sent: string[] = []
  page.on('request', (request) => request.method() === 'PUT' && sent.push(request.url()))
  await change()
  await look(page, 'change', card)
  await card.getByRole('button', { name: 'Save' }).click()
  await expect(card.getByRole('button', { name: 'Save' })).toHaveCount(0)
  expect(sent).toEqual([])
  await change()
  await card.getByRole('button', { name: 'Cancel' }).click()
  await expect(menu).toBeFocused()

  // The server knows no such zone: it says why at the field, and the choice stays.
  await page.route('**/schedules/1', (route) =>
    route.continue({ postData: route.request().postData()!.replace('Asia/Tokyo', '+09:00') }),
  )
  await change()
  await choose(page, card, 'Choose a time zone', 'tokyo')
  await card.getByRole('button', { name: 'Save' }).click()
  await expect(card.getByRole('alert')).toContainText('`+09:00` is an offset')
  await expect(card.getByRole('button', { name: 'Choose a time zone' })).toHaveText('Asia/Tokyo')
  expect(await saved(page)).toEqual([before])
  await look(page, 'refused', card)
  await page.unroute('**/schedules/1')
  await card.getByRole('button', { name: 'Save' }).click()
  await expect(card.getByText(/^Next time: \w{3} \d+ \w{3} at 07:45 there, .* at 17:45 where you are$/)).toBeVisible()
  await expect(menu).toBeFocused()
  await expect(card.getByText('On', { exact: true })).toBeVisible()
  await look(page, 'other-zone', page.getByRole('heading', { name: 'Schedules' }))
})

test('a schedule with a problem says so, and removing it turns its workflow off', async ({ page }) => {
  const why = 'This computer knows no time zone `Asia/Tokyo`: use one such as Europe/Lisbon'
  await page.route('**/schedules', async (route) => {
    const answer = await route.fetch()
    const { schedules } = await answer.json()
    await route.fulfill({ response: answer, json: { schedules: schedules.map((one: object) => ({ ...one, problem: why })) } })
  })
  await openPolvo(page)
  const card = page.getByRole('group', { name: 'Monday to Friday at 07:45' })
  await expect(card.getByRole('status')).toHaveText(`This schedule cannot start: ${why}`)
  await expect(card.getByText('Next time')).toHaveCount(0)
  await look(page, 'problem', page.getByRole('heading', { name: 'Schedules' }))

  const menu = card.getByRole('button', { name: /^Change or remove/ })
  await menu.click()
  await page.getByRole('button', { name: 'Remove', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Remove this schedule?' })
  await look(page, 'remove', card)
  await page.keyboard.press('Escape')
  await expect(menu).toBeFocused()
  await menu.click()
  await page.getByRole('button', { name: 'Remove', exact: true }).click()
  await dialog.getByRole('button', { name: 'Remove schedule' }).click()
  await expect(card).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Schedules' })).toBeFocused()
  await expect(page.getByText('no longer has this event')).toHaveCount(0)
  expect(await saved(page)).toEqual([])
  const { subscriptions } = await api(page, 'GET', `/${spaceId}/extensions/polvo/events`)
  expect(subscriptions).toMatchObject([{ event: 'polvo.task-done' }])
})
