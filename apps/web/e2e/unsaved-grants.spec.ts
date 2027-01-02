import { mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

type Field = 'skills' | 'projects' | 'credential_aliases'

const settings = async (page: Page, section: string) => {
  await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Settings', exact: true }).click()
  await page
    .getByRole('navigation', { name: 'Settings sections' })
    .getByRole('button', { name: section, exact: true })
    .click()
}
const group = (page: Page, heading: string) =>
  page.locator('.pref-group').filter({ has: page.getByRole('heading', { name: heading, exact: true }) })

/** Adds or removes one in the picker of the agent, without saving. */
const pick = async (page: Page, kind: string, heading: string, name: string) => {
  await group(page, heading).getByRole('button', { name: `Add ${kind}` }).click()
  const picker = page.getByRole('dialog', { name: `Add ${kind}` })
  await picker.getByRole('button', { name: new RegExp(`^${name}`) }).click()
  await picker.getByRole('button', { name: 'Done' }).click()
}
const save = async (page: Page) => {
  await page.getByRole('button', { name: 'Save changes' }).click()
  await expect(page.getByText('Saved', { exact: true })).toBeVisible()
}

test.describe('What an agent is given, while an edit of it is not saved', () => {
  let polvo: Polvo
  let page: Page
  let space: string

  const api = async (method: string, path: string, data?: unknown) => {
    const res = await page.request.fetch(`${polvo.url}/api/v1/spaces${path}`, {
      method,
      headers: { Origin: polvo.url },
      data,
    })
    expect(res.ok(), await res.text()).toBe(true)
    return res.json()
  }
  const has = async (field: Field): Promise<string[]> => (await api('GET', `/${space}`)).agents[0][field]
  const attach = async (name: string) => {
    mkdirSync(join(polvo.home, name), { recursive: true })
    await api('POST', `/${space}/projects`, { local_path: join(polvo.home, name), alias: name })
  }
  const addSkill = (name: string) =>
    api('POST', `/${space}/file`, {
      root: 'skills',
      path: `${name}/SKILL.md`,
      text: `---\nname: ${name}\ndescription: Test\n---\n\nBe careful.\n`,
    })
  const addCredential = (alias: string) =>
    api('POST', `/${space}/credentials/services`, {
      alias,
      upstream_origin: 'https://api.example.com',
      scheme: 'bearer',
      secret: 'made-up',
    })
  /** The main agent has these, and its settings are open. */
  const start = async (fields: Partial<Record<Field, string[]>>) => {
    await api('PATCH', `/${space}/agents/polvo`, fields)
    await page.reload()
    await settings(page, 'Agents')
  }
  /** The page reads the open space again, and that fails until `answerAgain`. */
  const failDetails = async () => {
    const details = `**/api/v1/spaces/${space}`
    await page.route(details, (route) => route.fulfill({ status: 500, json: {} }))
    const failed = page.waitForResponse((res) => res.url().endsWith(`/spaces/${space}`) && res.status() === 500)
    // The event of this change makes the page read the space again.
    await api('PATCH', `/${space}/agents/polvo`, { role: 'Lead' })
    await failed
    return { answerAgain: () => page.unroute(details) }
  }
  const notLoaded = () => page.getByRole('alert').filter({ hasText: 'did not load' })
  const role = () => page.getByLabel('Role', { exact: true })
  const saveButton = () => page.getByRole('button', { name: 'Save changes' })
  const unsavedChanges = () => page.getByText('Unsaved changes')
  const tryAgain = () => notLoaded().getByRole('button', { name: 'Try again' })
  /** Where the focus goes once Try again has brought the settings. */
  const editor = () => page.locator('.agent-editor:not([role])')
  const expectNothingToTick = async () => {
    await expect(page.getByRole('button', { name: 'Space access' })).toHaveCount(0)
    for (const kind of ['skill', 'project', 'credential'])
      await expect(page.getByRole('button', { name: `Add ${kind}` })).toHaveCount(0)
  }
  /** The read that follows the next save fails, until `answerAgain`. */
  const saveWithoutReadBack = async () => {
    const details = `**/api/v1/spaces/${space}`
    // A save of the spaces also reads before it sends, and that read is answered.
    let sent = false
    const note = (request: { method: () => string }) => (sent ||= request.method() === 'PATCH')
    page.on('request', note)
    await page.route(details, (route) => (sent ? route.fulfill({ status: 500, json: {} }) : route.continue()))
    await saveButton().click()
    await expect(notLoaded()).toBeVisible()
    page.off('request', note)
    return { answerAgain: () => page.unroute(details) }
  }
  /** Everything of an agent that starts from what it has now. */
  const expectNothingToEdit = async () => {
    await expect(role()).toBeHidden()
    await expectNothingToTick()
  }
  /** The next save waits until it is answered. */
  const holdSave = async () => {
    let answer = () => {}
    const held = new Promise<void>((done) => (answer = done))
    await page.route('**/agents/*', async (route) => {
      if (route.request().method() === 'PATCH') await held
      await route.continue()
    })
    return async () => {
      const saved = page.waitForResponse((response) => response.request().method() === 'PATCH')
      answer()
      await saved
      await page.unrouteAll({ behavior: 'wait' })
    }
  }

  test.beforeAll(async ({ browser }) => {
    polvo = await startPolvo(4381, 40)
    page = await (await browser.newContext({ viewport: { width: 1300, height: 900 } })).newPage()
    await signIn(page, polvo)
  })
  test.beforeEach(async ({}, info) => {
    const name = `space-${info.testId}-${info.retry}`
    space = (await api('POST', '', { root_path: join(polvo.dataDir, name), name })).id
    await page.evaluate((id) => localStorage.setItem('pv2.live-space', JSON.stringify(id)), space)
  })
  test.afterAll(async () => {
    await page?.context().close()
    await polvo?.stop()
  })

  test('a project given in Space stays, and the unsaved removal of another is saved', async () => {
    await attach('first')
    await attach('second')
    await start({ projects: ['first', 'second'] })
    await group(page, 'Projects').getByRole('button', { name: 'Remove second' }).click()

    await settings(page, 'Space')
    await group(page, 'Projects').getByRole('button', { name: 'Add project' }).click()
    const sheet = page.getByRole('dialog', { name: 'Add project' })
    mkdirSync(join(polvo.home, 'third'), { recursive: true })
    await sheet.getByRole('textbox', { name: 'Project folder' }).fill(join(polvo.home, 'third'))
    await sheet.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(sheet).toHaveCount(0)

    await settings(page, 'Agents')
    await expect(group(page, 'Projects').locator('.pref-row strong')).toHaveText(['first', 'third'])
    await save(page)
    expect(await has('projects')).toEqual(['first', 'third'])
  })

  test('a project removed from the space does not come back with an unsaved edit', async () => {
    await attach('fourth')
    await attach('fifth')
    await start({ projects: ['fourth'], skills: [] })
    await pick(page, 'project', 'Projects', 'fifth')
    await page.getByLabel('Role', { exact: true }).fill('Pilot')

    await settings(page, 'Space')
    const row = page.locator('.project-row').filter({ hasText: 'fifth' })
    await row.getByRole('button', { name: 'Remove', exact: true }).click()
    await expect(row).toHaveCount(0)
    // Added again for nobody, it is not the agent's either.
    await group(page, 'Projects').getByRole('button', { name: 'Add project' }).click()
    const sheet = page.getByRole('dialog', { name: 'Add project' })
    await sheet.getByRole('textbox', { name: 'Project folder' }).fill(join(polvo.home, 'fifth'))
    await sheet.getByRole('button', { name: 'Polvo' }).click()
    await sheet.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(sheet).toHaveCount(0)

    await settings(page, 'Agents')
    await expect(page.getByLabel('Role', { exact: true })).toHaveValue('Pilot')
    await expect(group(page, 'Projects').locator('.pref-row strong')).toHaveText(['fourth'])
    await save(page)
    expect(await has('projects')).toEqual(['fourth'])
  })

  test('a skill assigned in Skills stays, and a deleted one does not come back', async () => {
    for (const name of ['alpha', 'beta', 'gamma']) await addSkill(name)
    await start({ skills: ['alpha'] })
    await group(page, 'Skills').getByRole('button', { name: 'Remove alpha' }).click()
    await pick(page, 'skill', 'Skills', 'beta')

    await settings(page, 'Skills')
    await page.getByRole('button', { name: /^gamma Test/ }).click()
    const editor = page.getByRole('dialog', { name: 'Edit skill' })
    await editor.getByRole('group', { name: 'Assigned agents' }).getByRole('button', { name: 'Polvo' }).click()
    await editor.getByRole('button', { name: 'Save skill' }).click()
    await expect.poll(() => has('skills')).toEqual(['alpha', 'gamma'])
    await page.getByRole('button', { name: 'Delete beta', exact: true }).click()
    await page.getByRole('dialog', { name: 'Delete beta?' }).getByRole('button', { name: 'Delete skill' }).click()
    await expect(page.getByRole('button', { name: 'Delete beta', exact: true })).toHaveCount(0)

    await settings(page, 'Agents')
    await expect(group(page, 'Skills').locator('.pref-row strong')).toHaveText(['gamma'])
    await save(page)
    expect(await has('skills')).toEqual(['gamma'])
  })

  test('a credential given elsewhere stays, and a removed one does not come back', async () => {
    for (const alias of ['one', 'two', 'three']) await addCredential(alias)
    await start({ credential_aliases: ['one'] })
    await group(page, 'Credentials').getByRole('button', { name: 'Remove one' }).click()
    await pick(page, 'credential', 'Credentials', 'two')

    await settings(page, 'Credentials')
    await page.getByRole('button', { name: /^two/ }).click()
    const sheet = page.getByRole('dialog', { name: 'Manage credential' })
    await sheet.getByRole('button', { name: 'Remove credential' }).click()
    await expect(sheet).toHaveCount(0)
    // As another tab would.
    await api('PATCH', `/${space}/agents/polvo`, { credential_aliases: ['one', 'three'] })

    await settings(page, 'Agents')
    await expect(group(page, 'Credentials').locator('.pref-row strong')).toHaveText(['three'])
    await save(page)
    expect(await has('credential_aliases')).toEqual(['three'])
  })

  test('a project taken away again while it is being saved is still to be saved', async () => {
    await attach('sixth')
    await start({ projects: [] })
    let answer = () => {}
    const undone = new Promise<void>((done) => (answer = done))
    await page.route('**/agents/*', async (route) => {
      if (route.request().method() === 'PATCH') await undone
      await route.continue()
    })
    await pick(page, 'project', 'Projects', 'sixth')
    const saved = page.waitForResponse((response) => response.request().method() === 'PATCH')
    await page.getByRole('button', { name: 'Save changes' }).click()
    await group(page, 'Projects').getByRole('button', { name: 'Remove sixth' }).click()
    answer()
    await saved
    await page.unroute('**/agents/*')
    await expect.poll(() => has('projects')).toEqual(['sixth'])
    await expect(page.getByRole('button', { name: 'Save changes' })).toBeEnabled()
    await expect(group(page, 'Projects')).toContainText('No projects assigned.')
    await save(page)
    expect(await has('projects')).toEqual([])
  })

  test.describe('shared from another space', () => {
    let second: string
    let third: string
    // The spaces of the other tests are listed too.
    const named = (name: string) => `${name} ${space}`
    const newSpace = async (name: string): Promise<string> =>
      (await api('POST', '', { root_path: join(polvo.dataDir, named(name)), name: named(name) })).id
    const scoutIn = async (id: string) =>
      (await api('GET', `/${id}`)).agents.some((agent: { id: string }) => agent.id === 'scout')
    const access = async (name: string) => {
      await page.getByRole('button', { name: 'Space access' }).click()
      await page.getByRole('option').filter({ hasText: name }).click()
      await page.keyboard.press('Escape')
    }

    /** Scout is in the open space and in `second`, and its settings are open. */
    test.beforeEach(async () => {
      second = await newSpace('Second')
      third = await newSpace('Third')
      await api('POST', `/${space}/agents`, { name: 'Scout', role: 'Guide', soul: 'You are Scout.' })
      await api('PATCH', `/${space}/agents/scout`, { space_ids: [space, second] })
      await page.reload()
      await settings(page, 'Agents')
      await page.locator('.agent-picks').getByRole('button').filter({ hasText: 'Scout' }).click()
      await expect(page.getByLabel('Role', { exact: true })).toHaveValue('Guide')
    })

    // The open space gets no event of a change that was made in another one.
    const shareFromSecond = () =>
      api('PATCH', `/${second}/agents/scout`, { space_ids: [space, second, third] })

    test('a save of another field leaves the agent in every space', async () => {
      await shareFromSecond()
      await page.getByLabel('Role', { exact: true }).fill('Pilot')
      await save(page)
      expect(await scoutIn(third)).toBe(true)
      expect(await scoutIn(second)).toBe(true)
    })

    test('a save of its access changes only the space that was chosen', async () => {
      await access(named('Second'))
      await shareFromSecond()
      await save(page)
      expect(await scoutIn(second)).toBe(false)
      expect(await scoutIn(third)).toBe(true)
      expect(await scoutIn(space)).toBe(true)
    })

    test('a space ticked and unticked while a save runs is no edit', async () => {
      await shareFromSecond()
      await role().fill('Pilot')
      const answer = await holdSave()
      await saveButton().click()
      // This page does not know that the agent is in Third.
      await access(named('Third'))
      await access(named('Third'))
      await answer()
      await expect(page.getByText('Saved', { exact: true })).toBeVisible()
      await expect(unsavedChanges()).toHaveCount(0)
      expect(await scoutIn(third)).toBe(true)
    })

    test('nothing can be ticked after its settings failed to load, and Try again brings them', async () => {
      await addSkill('epsilon')
      await api('PATCH', `/${space}/agents/scout`, { skills: ['epsilon'] })
      await shareFromSecond()
      const { answerAgain } = await failDetails()
      await expect(notLoaded()).toContainText('Scout')
      await expectNothingToTick()
      await expect(role()).toHaveValue('Guide')

      // Still away: it says so again, and the focus stays for one more try.
      const refused = page.waitForResponse((res) => res.url().endsWith(`/spaces/${space}`) && res.status() === 500)
      await notLoaded().getByRole('button', { name: 'Try again' }).press('Enter')
      await refused
      await expect(notLoaded().getByRole('button', { name: 'Try again' })).toBeFocused()
      await answerAgain()
      await notLoaded().getByRole('button', { name: 'Try again' }).click()
      await expect(page.getByLabel('Role', { exact: true })).toHaveValue('Guide')
      await expect(notLoaded()).toHaveCount(0)

      // Two clicks on what it has are no edit now.
      await access(named('Third'))
      await access(named('Third'))
      await pick(page, 'skill', 'Skills', 'epsilon')
      await pick(page, 'skill', 'Skills', 'epsilon')
      await expect(page.getByText('Unsaved changes')).toHaveCount(0)
      await page.getByLabel('Role', { exact: true }).fill('Pilot')
      await save(page)
      expect(await scoutIn(third)).toBe(true)
      expect((await api('GET', `/${space}`)).agents.find((a: { id: string }) => a.id === 'scout').skills).toEqual([
        'epsilon',
      ])
    })

    test('a space that was saved is not taken away again after the editor was left', async () => {
      await shareFromSecond()
      await page.reload()
      await settings(page, 'Agents')
      const picks = page.locator('.agent-picks').getByRole('button')
      await picks.filter({ hasText: 'Scout' }).click()
      await access(named('Third'))
      const { answerAgain } = await saveWithoutReadBack()
      expect(await scoutIn(third)).toBe(false)
      await picks.filter({ hasText: 'Polvo' }).click()
      await shareFromSecond()
      await answerAgain()
      await tryAgain().click()
      await expect(role()).toBeVisible()

      await picks.filter({ hasText: 'Scout' }).click()
      await expect(page.getByRole('button', { name: 'Space access' })).toContainText(named('Third'))
      await expect(unsavedChanges()).toHaveCount(0)
      await role().fill('Pilot')
      await save(page)
      // A space that it comes back to gives it another id, so it is known by its name.
      const agents: { name: string }[] = (await api('GET', `/${third}`)).agents
      expect(agents.map((agent) => agent.name)).toContainEqual(expect.stringMatching(/^Scout/))
    })

    test('the last space is not taken away: the server refuses, and the edit stays', async () => {
      await access('Current')
      // Elsewhere it leaves the other space, so the open one is its last.
      await api('PATCH', `/${space}/agents/scout`, { space_ids: [space] })
      await page.getByRole('button', { name: 'Save changes' }).click()
      await expect(page.getByText('an agent must remain in at least one space')).toBeVisible()
      await expect(page.getByText('Unsaved changes')).toBeVisible()
      expect(await scoutIn(space)).toBe(true)
    })
  })

  test('what is being typed stays when a later read fails, and is saved only after a good one', async () => {
    await start({})
    const sent: string[] = []
    const count = (request: { method: () => string; url: () => string }) => {
      if (request.method() === 'PATCH') sent.push(request.url())
    }
    page.on('request', count)
    const personality = page.getByRole('textbox', { name: 'Personality' })
    await personality.click()
    await page.keyboard.press('Control+End')
    await page.keyboard.type(' Be brief')
    const { answerAgain } = await failDetails()
    await expect(notLoaded()).toBeVisible()
    await expect(personality).toBeFocused()
    await page.keyboard.type(' and kind.')
    await expect(personality).toContainText('Be brief and kind.')
    await expectNothingToTick()
    await expect(saveButton()).toBeDisabled()
    await page.keyboard.press('Control+s')
    await role().fill('Pilot')
    await expect(role()).toBeFocused()

    await answerAgain()
    await tryAgain().press('Enter')
    await expect(notLoaded()).toHaveCount(0)
    await expect(editor()).toBeFocused()
    expect(sent).toEqual([])
    await save(page)
    page.off('request', count)
    const [main] = (await api('GET', `/${space}`)).agents
    expect(main.role).toBe('Pilot')
    expect(main.soul).toContain('Be brief and kind.')
  })

  test('what was saved stays on screen when the read after the save fails', async () => {
    await start({})
    await api('PATCH', `/${space}/agents/polvo`, { role: 'Lead' })
    await expect(role()).toHaveValue('Lead')
    await role().fill('Captain')
    const { answerAgain } = await saveWithoutReadBack()
    await expect(saveButton()).toBeDisabled()
    await expect(role()).toHaveValue('Captain')
    await expect(page.getByText('Saved', { exact: true })).toBeVisible()
    await expect(unsavedChanges()).toHaveCount(0)
    // What is typed now is not saved, also when it is what the agent had before the save.
    await role().fill('Lead')
    await expect(unsavedChanges()).toBeVisible()
    await answerAgain()
    await tryAgain().click()
    await expect(notLoaded()).toHaveCount(0)
    await expect(role()).toHaveValue('Lead')
    await expect(unsavedChanges()).toBeVisible()
    await save(page)
    expect((await api('GET', `/${space}`)).agents[0].role).toBe('Lead')
  })

  test('Cancel after a save that was not read back keeps what was saved, to type on', async () => {
    await start({})
    const personality = page.getByRole('textbox', { name: 'Personality' })
    const typeOn = async (text: string) => {
      await personality.click()
      await page.keyboard.press('Control+End')
      await page.keyboard.type(text)
    }
    await role().fill('Captain')
    await typeOn(' Be brief.')
    const { answerAgain } = await saveWithoutReadBack()
    // Typed after the save, and taken back: what was saved is still there.
    await role().fill('Pilot')
    await page.getByRole('button', { name: 'Cancel' }).click()
    await expect(role()).toHaveValue('Captain')
    await expect(personality).toContainText('Be brief.')
    await expect(unsavedChanges()).toHaveCount(0)
    await typeOn(' Be kind.')
    await answerAgain()
    await tryAgain().click()
    await expect(notLoaded()).toHaveCount(0)
    await save(page)
    const [main] = (await api('GET', `/${space}`)).agents
    expect(main.role).toBe('Captain')
    expect(main.soul).toMatch(/Be brief\..*Be kind\./s)
  })

  test('Cancel waits for a running save, so what it sends is kept when the read after it fails', async () => {
    await start({})
    await role().fill('Captain')
    let answer = () => {}
    const held = new Promise<void>((done) => (answer = done))
    await page.route('**/agents/polvo', async (route) => {
      if (route.request().method() === 'PATCH') await held
      await route.continue()
    })
    const readBack = saveWithoutReadBack()
    const cancel = page.getByRole('button', { name: 'Cancel' })
    // The save runs from here on.
    await expect(saveButton()).toBeDisabled()
    // Forced: a press does nothing here, and a plain click would wait until the button can be pressed.
    await cancel.click({ force: true })
    await expect(role()).toHaveValue('Captain')
    await expect(cancel).toBeDisabled()
    answer()
    const { answerAgain } = await readBack
    await expect(role()).toHaveValue('Captain')
    await page.unroute('**/agents/polvo')
    await answerAgain()
  })

  test('a field that was saved is not unsaved again after the editor was left', async () => {
    await start({})
    await role().fill('Captain')
    const { answerAgain } = await saveWithoutReadBack()
    await settings(page, 'Space')
    await answerAgain()
    await api('PATCH', `/${space}/agents/polvo`, { role: 'Pilot' })
    await settings(page, 'Agents')
    await expect(role()).toHaveValue('Pilot')
    await expect(unsavedChanges()).toHaveCount(0)
  })

  test('a skill cannot be assigned in Skills while the settings of the agent are not loaded', async () => {
    await addSkill('eta')
    await start({ skills: [] })
    await settings(page, 'Skills')
    const { answerAgain } = await failDetails()
    await page.getByRole('button', { name: /^eta Test/ }).click()
    const skill = page.getByRole('dialog', { name: 'Edit skill' })
    await skill.getByRole('group', { name: 'Assigned agents' }).getByRole('button', { name: 'Polvo' }).click()
    await skill.getByRole('button', { name: 'Save skill' }).click()
    await expect(page.getByText('The settings of this agent did not load.')).toBeVisible()
    await answerAgain()
    expect(await has('skills')).toEqual([])
  })

  test('nothing can be edited while the settings of the agent are loading', async () => {
    await start({})
    const name = `Slow ${space}`
    const slow = (await api('POST', '', { root_path: join(polvo.dataDir, name), name })).id
    await page.reload()
    await settings(page, 'Agents')
    let answer = () => {}
    const held = new Promise<void>((done) => (answer = done))
    await page.route(`**/api/v1/spaces/${slow}`, async (route) => {
      await held
      await route.continue()
    })
    // What failed in the space before says nothing about this one.
    const { answerAgain } = await failDetails()
    await expect(notLoaded()).toBeVisible()
    await page.getByRole('button', { name: /^space-/ }).first().click()
    await page.getByRole('button', { name, exact: true }).click()
    await settings(page, 'Agents')
    await expect(page.getByRole('status').filter({ hasText: 'Loading the settings of Polvo' })).toBeVisible()
    await expect(notLoaded()).toHaveCount(0)
    await expectNothingToEdit()
    answer()
    await expect(page.getByLabel('Role', { exact: true })).toBeVisible()
    await expect(page.getByRole('button', { name: 'Space access' })).toBeVisible()
    await page.unroute(`**/api/v1/spaces/${slow}`)
    await answerAgain()
  })

  test('an open list closes when the settings fail to load', async () => {
    await addSkill('zeta')
    await start({ skills: ['zeta'] })
    await group(page, 'Skills').getByRole('button', { name: 'Add skill' }).click()
    const picker = page.getByRole('dialog', { name: 'Add skill' })
    await expect(picker).toBeVisible()
    const { answerAgain } = await failDetails()
    await expect(notLoaded()).toBeVisible()
    await expect(picker).toHaveCount(0)
    await answerAgain()
  })

  test('a skill that is being written stays when the settings fail to load', async () => {
    await start({ skills: [] })
    await group(page, 'Skills').getByRole('button', { name: 'Add skill' }).click()
    await page.getByRole('dialog', { name: 'Add skill' }).getByRole('button', { name: 'Create skill' }).click()
    const editor = page.getByRole('dialog', { name: 'New skill' })
    await editor.getByLabel('Name').fill('Half written')
    const { answerAgain } = await failDetails()
    await expect(notLoaded()).toBeAttached()
    await expect(editor.getByLabel('Name')).toBeVisible()
    await expect(editor.getByLabel('Name')).toHaveValue('Half written')
    await answerAgain()
  })

  test('an unsaved removal stays while the settings of the agent are not loaded', async () => {
    await addSkill('delta')
    await start({ skills: ['delta'] })
    await group(page, 'Skills').getByRole('button', { name: 'Remove delta' }).click()
    await settings(page, 'Space')

    const { answerAgain } = await failDetails()
    // Only the loaded details have the projects of the space.
    await expect(group(page, 'Projects')).toHaveCount(0)
    await settings(page, 'Agents')
    await expect(notLoaded()).toBeVisible()

    await answerAgain()
    await tryAgain().press('Enter')
    await expect(editor()).toBeFocused()
    await api('PATCH', `/${space}/agents/polvo`, { role: 'Pilot' })
    await expect(page.getByLabel('Role', { exact: true })).toHaveValue('Pilot')
    await expect(group(page, 'Skills')).toContainText('No skills assigned.')
    await save(page)
    expect(await has('skills')).toEqual([])
  })
})
