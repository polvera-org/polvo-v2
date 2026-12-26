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
