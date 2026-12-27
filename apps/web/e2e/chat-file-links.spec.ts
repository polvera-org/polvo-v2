import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo } from './polvo'

const REPORT = 'agents/polvo/deliverables/20261226-1840-report.md'

test('a link in an answer opens the file beside the chat, also one that comes later', async ({ page }) => {
  const polvo = await startPolvo(4315, 40)
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const space = join(polvo.dataDir, 'space')
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: space, name: 'Links' },
    })
    expect(created.ok()).toBe(true)
    const write = (path: string, text: string) => {
      mkdirSync(dirname(join(space, path)), { recursive: true })
      writeFileSync(join(space, path), text)
    }
    write(REPORT, '# Sales in December\n\nUp by a third.\n\n| Week | Orders |\n| --- | --- |\n| 50 | 120 |\n| 51 | 163 |\n')
    write('tasks/launch/plan.md', '# Launch plan\n')
    await page.reload()

    // The scripted agent repeats what it is told, so these links are in its answer.
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat
      .getByRole('textbox', { name: 'Message Polvo' })
      .fill(
        `[Sales report](${REPORT}), [the plan](/workspace/tasks/launch/plan.md), ` +
          '[one for later](/workspace/self/deliverables/later.md), [the site](https://example.com), [the code](src/main.rs)',
      )
    await chat.getByRole('button', { name: 'Send message' }).click()
    const answer = chat.locator('.pv-content-chat-markdown')
    await expect(answer).toContainText('Scripted reply complete')
    await expect(answer.getByRole('link', { name: 'the site' })).toHaveAttribute('target', '_blank')
    await expect(answer.getByText('the code')).toHaveAttribute('title', 'This link cannot be opened here')
    await shots(page, 'link')

    const report = page.getByRole('region', { name: '20261226-1840-report.md' })
    const link = answer.getByRole('button', { name: 'Sales report' })
    await link.focus()
    await page.keyboard.press('Enter')
    await expect(report.getByRole('heading', { name: 'Sales in December' })).toBeVisible()
    await expect(chat).toBeVisible()
    await shots(page, 'open')
    // Again: the pane that is there, not a second one.
    await link.click()
    await expect(report).toHaveCount(1)

    await answer.getByRole('button', { name: 'the plan' }).click()
    await expect(page.getByRole('heading', { name: 'Launch plan' })).toBeVisible()

    await answer.getByRole('button', { name: 'one for later' }).click()
    await expect(page.getByText('File not found')).toBeVisible()
    await expect(page.getByText('agents/polvo/deliverables/later.md', { exact: true })).toBeVisible()
    const words = page.locator('.pv-content-empty', { hasText: 'File not found' })
    await expect(words).toContainText(
      'If an agent is still working on it, it shows here when the turn ends. If not, it was moved, deleted or not saved.',
    )
    for (const width of [390, 1440]) {
      await page.setViewportSize({ width, height: 900 })
      await expect(words).toBeVisible()
      expect(await words.evaluate((box) => box.scrollWidth - box.clientWidth)).toBe(0)
      await shots(page, `not-found-${width}`)
    }
    write('agents/polvo/deliverables/later.md', '# Here now\n')
    await expect(page.getByRole('heading', { name: 'Here now' })).toBeVisible()
    await expect(page.getByText('File not found')).toHaveCount(0)
    // There was no room for a third file pane: it took the place of the plan, the newest, and the chat stays.
    const panes = page.locator('.pw-pane')
    await expect(panes).toHaveCount(3)
    await expect(page.getByRole('heading', { name: 'Launch plan' })).toHaveCount(0)
    await expect(chat).toBeVisible()

    // What is typed in a file that makes room is still there when the file is shown again.
    await answer.getByRole('button', { name: 'the plan' }).click()
    const plan = page.getByRole('region', { name: 'plan.md' })
    await plan.getByRole('button', { name: 'Edit', exact: true }).click()
    await plan.getByRole('textbox').click()
    await page.keyboard.press('End')
    await page.keyboard.type('Typed and not saved')
    await answer.getByRole('button', { name: 'one for later' }).click()
    await expect(plan).toHaveCount(0)
    await answer.getByRole('button', { name: 'the plan' }).click()
    await expect(plan).toContainText('Typed and not saved')

    // The search was asked for from the pane that makes room, so the keyboard goes on from the one it opens.
    await plan.getByRole('textbox').click()
    await page.keyboard.press('ControlOrMeta+k')
    await page.getByRole('combobox', { name: 'Find anything' }).fill('later.md')
    await expect(page.getByRole('option', { name: /later\.md/ })).toBeVisible()
    await page.keyboard.press('Shift+Enter')
    await expect(plan).toHaveCount(0)
    const found = panes.filter({ has: page.getByRole('heading', { name: 'Here now' }) })
    await expect.poll(() => found.evaluate((pane) => pane.contains(document.activeElement))).toBe(true)
    await expect(panes).toHaveCount(3)
    await shots(page, 'reused')

    // The log of the turn shows the same answer, and its links open the same way.
    await chat.getByRole('button', { name: 'Log of this turn' }).click()
    const log = page.getByRole('region', { name: 'Turn', exact: true })
    await shots(page, 'log')
    await log.getByRole('button', { name: 'Sales report' }).click()
    await expect(report.getByRole('heading', { name: 'Sales in December' })).toBeVisible()
    await expect(report).toHaveCount(1)
  } finally {
    await polvo.stop()
  }
})

test('a file that an agent made is a card, also before it is there', async ({ page }) => {
  const polvo = await startPolvo(4316, 40)
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const space = join(polvo.dataDir, 'space')
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: space, name: 'Cards' },
    })
    expect(created.ok()).toBe(true)
    const write = (path: string, text: string) => {
      mkdirSync(dirname(join(space, path)), { recursive: true })
      writeFileSync(join(space, path), text)
    }
    write(REPORT, `# Sales in December\n\n${'x'.repeat(4000)}\n`)
    await page.reload()

    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    // The first line is the scripted agent's own, so the links start a paragraph of their own.
    await chat
      .getByRole('textbox', { name: 'Message Polvo' })
      .fill(
        `Here.\n\n- [Sales report](${REPORT})\n- [Later](/workspace/self/deliverables/later.csv)\n\n` +
          `In a sentence, [the report](${REPORT}) stays a link.`,
      )
    await chat.getByRole('button', { name: 'Send message' }).click()
    const answer = chat.locator('.pv-content-chat-markdown')
    await expect(answer).toContainText('stays a link')

    // The link's own words name the card, and the name of the file stays beside its kind.
    const card = answer.getByRole('button', { name: /^Sales report/ })
    await expect(card).toContainText('report.md · Markdown · 4 KB')
    await expect(card).toHaveAttribute('title', `Sales report\n${REPORT}`)
    await expect(answer.getByRole('button', { name: 'the report', exact: true })).not.toHaveClass(/pv-file-card/)
    const later = answer.getByRole('button', { name: /^Later/ })
    await expect(later).toContainText('later.csv · Spreadsheet · Not found')
    const before = await later.boundingBox()
    await shots(page, 'cards')

    write('agents/polvo/deliverables/later.csv', 'week,orders\n50,120\n')
    await expect(later).toContainText('Spreadsheet · 19 B')
    expect(await later.boundingBox()).toEqual(before)

    const report = page.getByRole('region', { name: '20261226-1840-report.md' })
    for (const key of ['Enter', 'Space']) {
      await card.focus()
      await page.keyboard.press(key)
      await expect(report.getByRole('heading', { name: 'Sales in December' })).toBeVisible()
      await expect(report).toHaveCount(1)
      await page.getByRole('button', { name: 'Close pane' }).last().click()
      await expect(report).toHaveCount(0)
    }
    await card.click()
    await expect(report).toHaveCount(1)
  } finally {
    await polvo.stop()
  }
})

test('a card does not say that its file was not found just as the turn ends', async ({ page }) => {
  // Slow enough to see the card while the scripted agent still writes its answer.
  const polvo = await startPolvo(4317, 1500)
  try {
    await page.clock.install()
    await signIn(page, polvo)
    const space = join(polvo.dataDir, 'space')
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: space, name: 'Ends' },
    })
    expect(created.ok()).toBe(true)
    await page.reload()

    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat
      .getByRole('textbox', { name: 'Message Polvo' })
      .fill('Here is [all](/workspace/wiki/gone.md).\n\n[Never](/workspace/self/deliverables/never.md)\n\nThat is all.')
    await chat.getByRole('button', { name: 'Send message' }).click()
    const card = chat.locator('.pv-content-chat-markdown .pv-file-card')
    await expect(card).toContainText('Not there yet', { timeout: 10_000 })
    // A shared file shows as soon as it is written, so no turn is waited for.
    await card.click()
    const pane = page.locator('.pv-content-empty', { hasText: 'deliverables/never.md' })
    await expect(pane.locator('strong')).toHaveText('Not here yet')
    await expect(pane).toContainText('If an agent is still working on it')
    await chat.getByRole('button', { name: 'all', exact: true }).click()
    const shared = page.locator('.pv-content-empty', { hasText: 'wiki/gone.md' })
    // Read once, while the turn still runs: waiting would pass when the turn ends.
    expect(await shared.locator('strong').textContent()).toBe('File not found')
    expect(await chat.getByRole('button', { name: 'Stop run' }).count()).toBe(1)
    await card.click()

    // From here the page's timers move only when this test says so.
    await page.clock.pauseAt(await page.evaluate(() => Date.now() + 100))
    await expect(chat.getByRole('button', { name: 'Stop run' })).toHaveCount(0, { timeout: 10_000 })
    await expect(card).toContainText('Not there yet')
    await expect(pane.locator('strong')).toHaveText('Not here yet')
    await page.clock.runFor(2000)
    await expect(card).toContainText('Not found')
    await expect(pane.locator('strong')).toHaveText('File not found')

    // With no turn running there is nothing to wait for.
    await page.reload()
    await expect(card).toContainText('Not found')
  } finally {
    await polvo.stop()
  }
})

test("a link that names an agent that is gone opens the file in the writer's folder", async ({ page }) => {
  const polvo = await startPolvo(4318, 40)
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const space = join(polvo.dataDir, 'space')
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: space, name: 'Gone' },
    })
    expect(created.ok()).toBe(true)
    mkdirSync(join(space, 'agents/polvo/deliverables'), { recursive: true })
    writeFileSync(join(space, 'agents/polvo/deliverables/x.md'), '# Still here\n')
    await page.reload()

    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    await chat
      .getByRole('textbox', { name: 'Message Polvo' })
      .fill('Here.\n\n[Old](agents/old-name/deliverables/x.md)\n\nThat is all.')
    await chat.getByRole('button', { name: 'Send message' }).click()

    const card = chat.locator('.pv-content-chat-markdown').getByRole('button', { name: /^Old/ })
    await expect(card).toContainText('Markdown · 13 B')
    await expect(card).toHaveAttribute('data-path', 'agents/polvo/deliverables/x.md')
    await card.click()
    await expect(page.getByRole('region', { name: 'x.md' }).getByRole('heading', { name: 'Still here' })).toBeVisible()
    await shots(page, 'gone-agent')

    // The log of the turn reads the link the same way.
    await chat.getByRole('button', { name: 'Log of this turn' }).click()
    const log = page.getByRole('region', { name: 'Turn', exact: true })
    await expect(log.getByRole('button', { name: /^Old/ })).toHaveAttribute('data-path', 'agents/polvo/deliverables/x.md')
  } finally {
    await polvo.stop()
  }
})
