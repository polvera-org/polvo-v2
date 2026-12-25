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

async function openAutomations(page: Page) {
  await page.goto(polvo.url)
  const password = page.getByLabel('Password', { exact: true })
  const automations = page.getByRole('button', { name: 'Automations', exact: true })
  await expect(password.or(automations).first()).toBeVisible()
  if (await password.isVisible()) {
    await password.fill(PASSWORD)
    await page.getByRole('button', { name: 'Sign in' }).click()
  }
  await automations.click()
  await expect(page.getByRole('heading', { name: 'Automations' })).toBeVisible()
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

test('the page says what an automation is, in words for who never heard of extensions', async ({ page }) => {
  await signIn(page, polvo)
  spaceId = (await api(page, 'POST', '', { root_path: join(polvo.dataDir, 'my-space'), name: 'My space' })).id
  // The page hears of no change, so only the button loads again.
  await page.route('**/spaces/*/events', (route) => route.abort())
  await page.route('**/schedules', (route) => route.abort())
  await openAutomations(page)
  await expect(page.getByText('The automations did not load.')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Schedules' })).toHaveCount(0)
  await look(page, 'failed', page.getByRole('heading', { name: 'Automations' }))
  await page.unroute('**/schedules')
  await page.getByRole('button', { name: 'Try again' }).press('Enter')
  await expect(page.getByRole('button', { name: 'Add a schedule' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'Automations' })).toBeFocused()

  await expect(page.getByText('This space has no workflow yet.')).toHaveCount(1)
  await expect(page.getByRole('group', { name: 'When a task is done' })).toBeVisible()
  expect(await page.locator('.automations h3').allTextContents()).toEqual(['Schedules', 'Tasks'])
  await expect(page.locator('main')).not.toContainText(/webhook|public address|who may start work|event|extension|connected|no actions|polvo\./i)
  await expect(page.getByRole('button', { name: /Remove connection|^Save$|^Connect$/ })).toHaveCount(0)
  await look(page, 'empty', page.getByRole('heading', { name: 'Automations' }))
})

test('the owner adds a schedule and turns a workflow on for it', async ({ page }) => {
  mkdirSync(join(polvo.dataDir, 'my-space/workflows'), { recursive: true })
  writeFileSync(join(polvo.dataDir, 'my-space/workflows/report.yaml'), REPORT)
  await openAutomations(page)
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
  const time = form.getByLabel('Time', { exact: true })
  // What is no time is said at the field, and nothing is sent.
  await time.fill('8:6')
  await time.press('Enter')
  await expect(form.getByRole('alert')).toHaveText('“8:6” is not a time. Type one such as 8:15 or 8 pm.')
  await expect(time).toBeFocused()
  await time.fill('')
  await time.press('Enter')
  await expect(form.getByRole('alert')).toHaveText('Type a time, such as 8:15 or 8 pm.')
  expect(await saved(page)).toEqual([])
  await time.fill('745')
  await expect(form.getByText('Read as 07:45.')).toBeVisible()
  await time.blur()
  await expect(time).toHaveValue('07:45')

  // What was chosen stays while the owner is away.
  await page.getByRole('button', { name: 'Tasks', exact: true }).click()
  await expect(form).toHaveCount(0)
  await page.getByRole('button', { name: 'Automations', exact: true }).click()
  await expect(time).toHaveValue('07:45')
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
  await expect(card.getByText('Monday to Friday at 07:45 will start report')).toBeVisible()
  await expect(card).not.toContainText('polvo.schedule')
  await look(page, 'review', card)
  await card.getByRole('button', { name: 'Turn on for this schedule' }).click()
  await expect(card.getByText('On', { exact: true })).toBeVisible()
  // It is on for the schedule only, and stands once.
  await expect(page.getByText('On', { exact: true })).toHaveCount(1)

  const done = page.getByRole('group', { name: 'When a task is done' })
  await done.getByRole('button', { name: 'Turn on a workflow' }).click()
  await expect(done.getByText('Each task that is done will start report in a chat with Polvo.')).toBeVisible()
  await done.getByRole('button', { name: 'Turn on for this automation' }).click()
  await expect(done.getByText('On', { exact: true })).toBeVisible()
  await expect(done).not.toContainText(/event|polvo\./)
  await look(page, 'on', page.getByRole('heading', { name: 'Schedules' }))
})

test('a schedule is changed, and a save without a change sends nothing', async ({ page }) => {
  await openAutomations(page)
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
  await expect(menu).toBeFocused()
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
  await openAutomations(page)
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
  expect(await saved(page)).toEqual([])
  const { subscriptions } = await api(page, 'GET', `/${spaceId}/extensions/polvo/events`)
  expect(subscriptions).toMatchObject([{ event: 'polvo.task-done' }])
})

test('a schedule that another window adds or removes shows here too', async ({ page }) => {
  await openAutomations(page)
  await expect(page.getByRole('button', { name: 'Add a schedule' })).toBeVisible()
  const time = { days: ['mon'], at: '08:00', zone: 'Asia/Kolkata' }
  const add = async () => (await api(page, 'POST', `/${spaceId}/schedules`, time)).schedules.at(-1).id
  const remove = (id: number) => api(page, 'DELETE', `/${spaceId}/schedules/${id}`)
  const card = page.getByRole('group', { name: 'Monday at 08:00' })
  const removed = page.getByRole('alert').filter({ hasText: 'This schedule was removed' })
  const change = async () => {
    await card.getByRole('button', { name: /^Change or remove/ }).click()
    await page.getByRole('button', { name: 'Change', exact: true }).click()
    await card.getByLabel('Time', { exact: true }).fill('9:07 pm')
  }
  const first = await add()
  await expect(card).toBeVisible()
  await remove(first)
  await expect(card).toHaveCount(0)
  await expect(removed).toHaveCount(0)

  // A form follows what another window saves, but for what was changed in it.
  const followed = await add()
  await card.getByRole('button', { name: /^Change or remove/ }).click()
  await page.getByRole('button', { name: 'Change', exact: true }).click()
  const put = (at: string, day: string) =>
    api(page, 'PUT', `/${spaceId}/schedules/${followed}`, { ...time, days: [day], at })
  await put('17:00', 'tue')
  const moved = page.getByRole('group', { name: 'Tuesday at 17:00' })
  const field = moved.getByLabel('Time', { exact: true })
  await expect(field).toHaveValue('17:00')
  await expect(moved.getByRole('button', { name: 'Tuesday', exact: true })).toHaveAttribute('aria-pressed', 'true')
  await field.fill('9:07 pm')
  await put('18:00', 'wed')
  const again = page.getByRole('group', { name: 'Wednesday at 18:00' })
  await expect(again.getByLabel('Time', { exact: true })).toHaveValue('9:07 pm')
  await again.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('group', { name: 'Wednesday at 21:07' })).toBeVisible()
  expect(await saved(page)).toMatchObject([{ days: ['wed'], at: '21:07' }])
  // Removed with its form open and nothing changed in it.
  await page.getByRole('button', { name: /^Change or remove/ }).click()
  await page.getByRole('button', { name: 'Change', exact: true }).click()
  await remove(followed)
  await expect(removed).toHaveText('This schedule was removedSomeone removed it in another window.')
  await page.getByRole('button', { name: 'Dismiss' }).click()

  // Removed while it is changed here.
  const second = await add()
  await change()
  await remove(second)
  await expect(removed).toContainText('was not saved: 9:07 pm.')
  await expect(card).toHaveCount(0)
  const dismiss = page.getByRole('button', { name: 'Dismiss' })
  await expect(dismiss).toBeFocused()
  await look(page, 'removed', page.getByRole('heading', { name: 'Schedules' }))
  await dismiss.press('Enter')
  await expect(removed).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Schedules' })).toBeFocused()

  // The save is what finds out.
  const third = await add()
  await change()
  await page.route(`**/schedules/${third}`, async (route) => {
    await remove(third)
    await route.continue()
  })
  await card.getByLabel('Time', { exact: true }).press('Enter')
  await expect(removed).toBeVisible()
  await expect(card).toHaveCount(0)
  await expect(dismiss).toBeFocused()
  expect(await saved(page)).toEqual([])
})

test('the schedules show while files change faster than Polvo answers', async ({ page }) => {
  await page.route(/\/(schedules|extensions\/polvo\/events)$/, async (route) => {
    await new Promise((done) => setTimeout(done, 700))
    await route.continue()
  })
  let count = 0
  const writing = setInterval(() => writeFileSync(join(polvo.dataDir, 'my-space/notes.md'), `${count++}`), 100)
  try {
    await openAutomations(page)
    await expect(page.getByRole('button', { name: 'Add a schedule' })).toBeVisible()
  } finally {
    clearInterval(writing)
  }
})

test('the card says what a changed workflow does to the times of its schedule', async ({ page }) => {
  await openAutomations(page)
  const time = { days: ['mon'], at: '08:00', zone: 'Asia/Kolkata' }
  const { id, event } = (await api(page, 'POST', `/${spaceId}/schedules`, time)).schedules.at(-1)
  type On = { workflow: string; state: string; event_waits: boolean }
  let on: On[] = []
  await page.route('**/extensions/polvo/events', async (route) => {
    const response = await route.fetch()
    const subscriptions = on.map((one) => ({ event, agent_id: 'polvo', ...one }))
    await route.fulfill({ response, json: { ...(await response.json()), subscriptions } })
  })
  const card = page.getByRole('group', { name: 'Monday at 08:00' })
  const changed = (workflow: string, event_waits: boolean) => ({ workflow, state: 'changed', event_waits })
  const approving = 'Approving starts a run for the oldest missed time; later ones may be dropped.'
  const show = async (next: On[]) => {
    on = next
    await openAutomations(page)
    await expect(card.getByText('changed after you approved it')).toBeVisible()
  }

  await show([changed('report', false)])
  await expect(card).not.toContainText('Approving')
  await show([changed('report', true)])
  await expect(card).toContainText(approving)
  await look(page, 'missed', card)

  const report = { workflow: 'report', state: 'approved', event_waits: false }
  const held = 'zeta. Of the times it misses, only one runs later.'
  await show([report, changed('zeta', false)])
  await expect(card.getByText(`Runs once more, then waits for ${held}`, { exact: true })).toBeVisible()
  await expect(card.getByText('On', { exact: true })).toBeVisible()
  await expect(card).not.toContainText('Approving')
  await show([report, changed('zeta', true)])
  await expect(card.getByText(`Waits for ${held}`, { exact: true })).toBeVisible()
  await expect(card.getByText('Waiting', { exact: true })).toBeVisible()
  await expect(card).toContainText(approving)
  await look(page, 'held', card)
  await api(page, 'DELETE', `/${spaceId}/schedules/${id}`)
})

test('an error names what started the workflow as the page does', async ({ page }) => {
  await openAutomations(page)
  const time = { days: ['mon'], at: '08:00', zone: 'Asia/Kolkata' }
  const { id, event } = (await api(page, 'POST', `/${spaceId}/schedules`, time)).schedules.at(-1)
  let errors = {}
  await page.route('**/extensions/polvo/events', async (route) => {
    const response = await route.fetch()
    await route.fulfill({ response, json: { ...(await response.json()), ...errors } })
  })
  const limit = (name: string) => `60 runs started within an hour, so ${name} did not start report`
  const main = page.locator('main')

  errors = {
    waiting_error: `${event} could not start its workflow: no space left`,
    last_error: limit('polvo.task-done'),
    paused_until: new Date(Date.now() + 1_800_000).toISOString(),
  }
  await openAutomations(page)
  await expect(main).toContainText('“Monday at 08:00” could not start its workflow: no space left')
  await expect(main).toContainText(limit('“When a task is done”'))
  await expect(main).not.toContainText('polvo.')
  await look(page, 'errors', page.getByRole('heading', { name: 'Automations' }))

  errors = { last_error: limit(event) }
  await api(page, 'DELETE', `/${spaceId}/schedules/${id}`)
  await openAutomations(page)
  await expect(main).toContainText(limit('a schedule that was removed'))
})

test('a schedule that comes runs its workflow, and its card moves on by itself', async ({ page }) => {
  // It waits for the next minute of the real clock, and up to 30 seconds more for Polvo to look.
  test.setTimeout(150_000)
  await openAutomations(page)
  const start = new Date(Date.now() + 65_000)
  const at = start.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit', timeZone: 'America/New_York' })
  const days = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun']
  const { schedules } = await api(page, 'POST', `/${spaceId}/schedules`, { days, at, zone: 'America/New_York' })
  const { event, next_at: first } = schedules.at(-1)
  const card = page.getByRole('group', { name: `Every day at ${at}` })
  await card.getByRole('button', { name: 'Turn on a workflow' }).click()
  await card.getByRole('button', { name: 'Turn on for this schedule' }).click()
  await expect(card.getByText('On', { exact: true })).toBeVisible()
  await expect(card.locator('time')).toHaveAttribute('datetime', first)

  await expect(card.locator('time')).not.toHaveAttribute('datetime', first, { timeout: 110_000 })
  await expect(card.getByText(`Next time: tomorrow at ${at}`)).toBeVisible()
  await expect(page.getByText(/^Last scheduled time or finished task: /)).toBeVisible()
  await look(page, 'came', page.getByRole('heading', { name: 'Schedules' }))
  await api(page, 'DELETE', `/${spaceId}/schedules/${event.split('-').at(-1)}`)
  await page.goto(polvo.url)
  await expect(page.getByText(new RegExp(`^polvo: Scheduled for .* at ${at}, America/New_York$`)).first()).toBeVisible()
})

test.describe('on a 12-hour clock', () => {
  test.use({ locale: 'en-US', timezoneId: 'Asia/Kolkata' })
  test('any time that is typed is read, shown and saved to the minute', async ({ page }) => {
    await openAutomations(page)
    await page.getByRole('button', { name: 'Add a schedule' }).click()
    const form = page.getByRole('group', { name: 'New schedule' })
    const time = form.getByLabel('Time', { exact: true })
    await expect(time).toHaveValue(/^08:00\sAM$/)
    await expect(form.getByRole('button', { name: 'Choose a time zone' })).toHaveText('Asia/Kolkata')
    for (const [text, read] of [
      ['8am', /^Read as 08:00\sAM\.$/],
      ['8pm', /^Read as 08:00\sPM\.$/],
      ['800', /^Read as 08:00\sAM\.$/],
      ['20:07', /^Read as 08:07\sPM\.$/],
      ['12am', /^Read as 12:00\sAM, midnight\.$/],
      ['12', /^Read as 12:00\sPM, noon\.$/],
    ] as const) {
      await time.fill(text)
      await expect(form.getByRole('status')).toHaveText(read)
    }
    await look(page, 'noon', form)
    // Clicking the button counts what is in the field, as Enter does.
    for (const [text, at] of [['12', '12:00'], ['8:07pm', '20:07']]) {
      if (!(await form.isVisible())) await page.getByRole('button', { name: 'Add a schedule' }).click()
      await time.fill(text)
      await choose(page, form, 'Choose a time zone', 'kyiv')
      await expect(form.getByRole('button', { name: 'Choose a time zone' })).toHaveText('Europe/Kyiv')
      await time.fill(text)
      await form.getByRole('button', { name: 'Add schedule' }).click()
      await expect(form).toHaveCount(0)
      expect((await saved(page)).at(-1)).toMatchObject({ at, zone: 'Europe/Kyiv' })
    }
  })

  test('the longest schedule fits a small phone, and goes together with its workflow', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 })
    await openAutomations(page)
    const days = ['mon', 'tue', 'wed', 'thu', 'sat', 'sun']
    const { schedules } = await api(page, 'POST', `/${spaceId}/schedules`, { days, at: '20:00', zone: 'Asia/Kolkata' })
    const card = page.getByRole('group', { name: 'Monday, Tuesday, Wednesday, Thursday, Saturday, and Sunday at 08:00' })
    /** Nothing sticks out of the card, and the page does not scroll sideways. */
    const fits = async () => {
      for (const box of [card, page.locator('.prefs-scroll')])
        expect(await box.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0)
    }
    await card.getByRole('button', { name: 'Turn on a workflow' }).click()
    const turnOn = card.getByRole('button', { name: /^Turn on for/ })
    await expect(turnOn).toBeEnabled()
    await fits()
    await turnOn.click()
    await expect(card.getByText('On', { exact: true })).toBeVisible()
    await fits()

    // Its file changed, so it asks again.
    writeFileSync(join(polvo.dataDir, 'my-space/workflows/report.yaml'), `# Changed\n${REPORT}`)
    await card.getByRole('button', { name: 'Review' }).click()
    await expect(card.getByRole('button', { name: /^Approve for/ })).toBeEnabled()
    await fits()

    // Another window removes it.
    await api(page, 'DELETE', `/${spaceId}/schedules/${schedules.at(-1).id}`)
    await expect(card).toHaveCount(0)
  })
})
