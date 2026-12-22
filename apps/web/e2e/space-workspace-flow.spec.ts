import { writeFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { signIn, startPolvo, type Polvo } from './polvo'

let polvo: Polvo
let spaceDir = ''

test.describe.serial('Workspace and Settings in a Git space', () => {
  test.use({ viewport: { width: 1440, height: 900 } })

  test.beforeAll(async () => {
    polvo = await startPolvo(4197, 40)
    spaceDir = join(polvo.dataDir, 'my-git-space')
  })

  test.afterAll(async () => {
    await polvo?.stop()
  })

  test('signs in, creates a real Git space, verifies History, Wiki Search, Settings/Files agreement, and 4 destinations', async ({
    page,
  }) => {
    await signIn(page, polvo)

    // Create a real Git space through the authenticated browser cookie session
    const created = await page.evaluate(
      async ({ rootPath }) => {
        const r = await fetch('/api/v1/spaces', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ root_path: rootPath, name: 'Workspace Flow' }),
        })
        return { status: r.status, body: await r.json() }
      },
      { rootPath: spaceDir },
    )
    expect(created.status).toBe(200)
    const spaceId = created.body.id as string

    // Create a wiki note linking to index.md and an external SOUL.md edit on disk
    mkdirSync(join(spaceDir, 'wiki'), { recursive: true })
    writeFileSync(
      join(spaceDir, 'wiki/decisions.md'),
      '# Decisions\n\n## Engine\n\nWe use Sandcrab. See [[index]] for home. PhraseMarker7731.\n',
    )
    writeFileSync(
      join(spaceDir, 'agents/polvo/SOUL.md'),
      '# Polvo\nEdited externally on disk.\n',
    )

    // Verify Settings (space detail) and Files API agree on external SOUL.md edit
    const agree = await page.evaluate(
      async ({ id }) => {
        const sp = await (await fetch(`/api/v1/spaces/${id}`)).json()
        const fl = await (await fetch(`/api/v1/spaces/${id}/file?root=agents&path=polvo/SOUL.md`)).json()
        // Trigger conflict save with stale revision
        const conflictResp = await fetch(`/api/v1/spaces/${id}/file`, {
          method: 'PUT',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            root: 'agents',
            path: 'polvo/SOUL.md',
            text: '# Unsaved User Draft\n',
            expected_revision: 'stale-rev-123',
          }),
        })
        return {
          soulFromSettings: sp.agents[0].soul,
          soulFromFile: fl.text,
          conflictStatus: conflictResp.status,
          conflictBody: await conflictResp.json(),
        }
      },
      { id: spaceId },
    )
    expect(agree.soulFromSettings).toContain('Edited externally on disk.')
    expect(agree.soulFromFile).toBe(agree.soulFromSettings)
    expect(agree.conflictStatus).toBe(409)
    expect(agree.conflictBody.error.code).toBe('revision_conflict')

    // Reload UI so BackendProvider picks up the new Git space
    await page.reload()

    // Search and exactly 4 destinations in Main navigation
    const mainNav = page.getByRole('navigation', { name: 'Main' })
    await expect(mainNav.getByRole('button')).toHaveCount(5)

    // Open collapsed History panel in Files sidebar and see real Git commit
    const historyBtn = page.getByRole('button', { name: /History/i })
    await expect(historyBtn).toBeVisible()
    await historyBtn.click()
    await expect(page.getByTestId('history')).toContainText('Initial space bootstrap')

    // One search finds agents and files by name, and notes by their text
    await page.getByRole('button', { name: 'Search', exact: true }).click()
    const finder = page.getByTestId('find-anything')
    const field = finder.getByRole('combobox', { name: 'Find anything' })
    await field.fill('polvo')
    await expect(finder.getByRole('group', { name: 'Agents' }).getByRole('option', { name: 'Polvo' })).toBeVisible()
    await field.fill('.md')
    await expect(finder.getByRole('group', { name: 'Files' }).getByRole('option').first()).toBeVisible()
    await field.fill('PhraseMarker7731')
    await expect(finder.getByRole('group', { name: 'Wiki' })).toContainText('Decisions')
    // Without semantic search, the result says it searched by words and how to search by meaning.
    await expect(finder.getByRole('status')).toHaveText(
      'Wiki searched by words. Install semantic search in Settings › Space to search by meaning.',
    )

    // A note keeps a 720px reading column in the middle of a wide pane
    await field.press('Enter')
    await expect(finder).toHaveCount(0)
    const note = page.getByRole('article').filter({ hasText: 'PhraseMarker7731' })
    const column = await note.evaluate((el) => {
      const { width, paddingLeft, paddingRight } = getComputedStyle(el)
      const [left, right] = [parseFloat(paddingLeft), parseFloat(paddingRight)]
      return { text: parseFloat(width) - left - right, uneven: left - right }
    })
    expect(column).toEqual({ text: 720, uneven: 0 })
  })
})
