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

test('a card shows a thumbnail or the first lines, and loads them only when it is looked at', async ({ page }) => {
  const polvo = await startPolvo(4321, 40)
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const space = join(polvo.dataDir, 'space')
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: space, name: 'Previews' },
    })
    expect(created.ok()).toBe(true)
    const folder = join(space, 'agents/polvo/deliverables')
    mkdirSync(folder, { recursive: true })
    // A real picture: a sunset of two colours.
    const png = Buffer.from(
      await page.evaluate(() => {
        const canvas = document.createElement('canvas')
        canvas.width = 320
        canvas.height = 200
        const draw = canvas.getContext('2d')!
        draw.fillStyle = '#f2994a'
        draw.fillRect(0, 0, 320, 200)
        draw.fillStyle = '#2f80ed'
        draw.fillRect(0, 120, 320, 80)
        return canvas.toDataURL('image/png').split(',')[1]
      }),
      'base64',
    )
    const many = Array.from({ length: 30 }, (_, i) => `n${i}.md`)
    for (const name of many) writeFileSync(join(folder, name), `Note ${name}\n`)
    writeFileSync(
      join(folder, 'notes.md'),
      '---\ntitle: x\n---\n# <img src=x onerror="document.title=1">\n\n**Sales** went [up](https://example.com)\nThird\nFourth\n',
    )
    writeFileSync(join(folder, 'empty.txt'), '')
    writeFileSync(join(folder, 'long.log'), 'x'.repeat(100_001))
    writeFileSync(join(folder, 'chart.png'), png)
    writeFileSync(join(folder, 'broken.png'), 'not a picture')
    writeFileSync(join(folder, 'huge.png'), Buffer.concat([png, Buffer.alloc(2_000_000)]))

    const asked: string[] = []
    page.on('request', (request) => {
      const url = new URL(request.url())
      if (url.pathname.includes('/agent-pictures/')) asked.push(url.pathname.split('/').at(-1)!)
      else if (url.searchParams.get('path')?.startsWith('polvo/deliverables/')) asked.push(url.searchParams.get('path')!.split('/').at(-1)!)
    })
    // What the cards ask for waits until the test has measured them.
    let release = () => {}
    const held = new Promise<void>((done) => (release = done))
    // Not the other reads: the list of files waits for those of the skills.
    await page.route(/\/agent-pictures\/|\/file\?root=agents&path=polvo%2Fdeliverables/, async (route) => {
      await held
      await route.continue()
    })
    await page.reload()

    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const composer = chat.getByRole('textbox', { name: 'Message Polvo' })
    const send = async (names: string[]) => {
      // The first line is the scripted agent's own, so the links start a paragraph of their own.
      await composer.fill(`Here.\n\n${names.map((name) => `- [${name}](deliverables/${name})`).join('\n')}\n\nDone.`)
      await chat.getByRole('button', { name: 'Send message' }).click()
    }
    const card = (name: string) =>
      chat.locator(`.pv-content-chat-markdown .pv-file-card[data-path$="/deliverables/${name}"]`)
    const preview = (name: string) => card(name).locator('.pv-file-card-preview')
    const height = async (name: string) => (await card(name).boundingBox())!.height

    await send(['notes.md', 'empty.txt', 'long.log', 'gone.md', 'chart.png', 'broken.png', 'huge.png'])
    await expect(card('huge.png')).toContainText('Picture · 2.0 MB')
    await expect(preview('notes.md').locator('.pv-file-card-bar')).toHaveCount(2)
    expect(await height('notes.md')).toBe(122)
    expect(await height('chart.png')).toBe(60)
    release()

    await expect(preview('notes.md').locator('bdi')).toHaveText([
      '# <img src=x onerror="document.title=1">',
      '**Sales** went [up](https://example.com)',
      'Third',
    ])
    await expect(preview('notes.md').locator('img, a, strong, h1')).toHaveCount(0)
    await expect(card('notes.md')).toHaveAccessibleName(/^notes\.md Markdown · \d+ B$/)
    await expect(preview('empty.txt')).toHaveText('Empty file')
    await expect(preview('long.log')).toHaveText('Too large to preview')
    await expect(preview('gone.md')).toHaveText('No preview')
    const picture = card('chart.png').locator('img')
    await expect(picture).toHaveJSProperty('naturalWidth', 320)
    await expect(picture).toHaveCSS('opacity', '1')
    for (const name of ['broken.png', 'huge.png']) {
      await expect(card(name).locator('img')).toHaveCount(0)
      await expect(card(name).locator('svg')).toBeVisible()
    }
    for (const name of ['notes.md', 'empty.txt', 'long.log', 'gone.md']) expect(await height(name)).toBe(122)
    for (const name of ['chart.png', 'broken.png', 'huge.png']) expect(await height(name)).toBe(60)
    expect([...new Set(asked)].sort()).toEqual(['broken.png', 'chart.png', 'empty.txt', 'notes.md'])
    await shots(page, 'previews')

    // A file that is written again has its new lines.
    writeFileSync(join(folder, 'empty.txt'), 'Now it says something\n')
    await expect(preview('empty.txt')).toHaveText('Now it says something')

    // Of many cards, only those that were on screen have loaded anything.
    await send(many)
    await expect(preview('n29.md')).toHaveText('Note n29.md')
    asked.length = 0
    await page.reload()
    await expect(preview('n29.md')).toHaveText('Note n29.md')
    await page.waitForLoadState('networkidle')
    expect(asked).not.toContain('n0.md')
    expect(asked.length).toBeLessThan(15)
    await card('n0.md').scrollIntoViewIfNeeded()
    await expect(preview('n0.md')).toHaveText('Note n0.md')
  } finally {
    await polvo.stop()
  }
})

test('a picture opens beside the chat, fitted to the width of the pane and never larger than its own size', async ({ page }) => {
  const polvo = await startPolvo(4333, 40)
  try {
    await page.setViewportSize({ width: 1440, height: 900 })
    await signIn(page, polvo)
    const space = join(polvo.dataDir, 'space')
    const created = await page.request.post(`${polvo.url}/api/v1/spaces`, {
      headers: { Origin: polvo.url },
      data: { root_path: space, name: 'Pictures' },
    })
    expect(created.ok()).toBe(true)
    const folder = join(space, 'agents/polvo/deliverables')
    mkdirSync(folder, { recursive: true })
    const draw = async (width: number, height: number) =>
      Buffer.from(
        await page.evaluate(
          ([width, height]) => {
            const canvas = document.createElement('canvas')
            canvas.width = width
            canvas.height = height
            const paint = canvas.getContext('2d')!
            paint.fillStyle = '#f2994a'
            paint.fillRect(0, 0, width, height)
            paint.fillStyle = '#2f80ed'
            paint.fillRect(0, height * 0.6, width, height * 0.4)
            return canvas.toDataURL('image/png').split(',')[1]
          },
          [width, height],
        ),
        'base64',
      )
    // Bytes after the end of a PNG are ignored: two pictures can have one size in bytes.
    const padded = (png: Buffer) => Buffer.concat([png, Buffer.alloc(20_000 - png.length)])
    writeFileSync(join(folder, 'small.png'), padded(await draw(120, 80)))
    writeFileSync(join(folder, 'wide.png'), await draw(3000, 1000))
    writeFileSync(join(folder, 'tall.png'), await draw(1000, 6000))
    writeFileSync(join(folder, 'huge.png'), Buffer.concat([await draw(320, 200), Buffer.alloc(2_000_000)]))
    writeFileSync(join(folder, 'broken.png'), 'not a picture')
    await page.reload()

    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const names = ['small.png', 'wide.png', 'tall.png', 'huge.png', 'broken.png', 'gone.png']
    await chat
      .getByRole('textbox', { name: 'Message Polvo' })
      .fill(`Here.\n\n${names.map((name) => `- [${name}](deliverables/${name})`).join('\n')}\n\nDone.`)
    await chat.getByRole('button', { name: 'Send message' }).click()
    const card = (name: string) =>
      chat.locator(`.pv-content-chat-markdown .pv-file-card[data-path$="/deliverables/${name}"]`)
    const pane = (name: string) => page.getByRole('region', { name, exact: true })
    const picture = (name: string) => pane(name).getByRole('img', { name, exact: true })
    const size = async (name: string) => (await picture(name).boundingBox())!

    await card('small.png').focus()
    await page.keyboard.press('Enter')
    await expect(picture('small.png')).toBeVisible()
    expect(await size('small.png')).toMatchObject({ width: 120, height: 80 })

    // Written again with the same number of bytes, while it is open.
    writeFileSync(join(folder, 'small.png'), padded(await draw(90, 60)))
    await expect(picture('small.png')).toHaveJSProperty('naturalWidth', 90)
    expect(await size('small.png')).toMatchObject({ width: 90, height: 60 })
    await shots(page, 'picture-small')
    // A checkered ground in both themes: dark and white lines of a transparent picture stay visible.
    for (const colorScheme of ['dark', 'light'] as const) {
      await page.emulateMedia({ colorScheme })
      await expect(picture('small.png')).toHaveCSS('background-image', /conic-gradient/)
      await expect(card('small.png').locator('img')).toHaveCSS('background-image', /conic-gradient/)
    }

    // Damaged, then whole again.
    writeFileSync(join(folder, 'small.png'), 'half a picture')
    await expect(pane('small.png')).toContainText("This picture can't be shown")
    writeFileSync(join(folder, 'small.png'), padded(await draw(120, 80)))
    await expect(picture('small.png')).toHaveJSProperty('naturalWidth', 120)

    await card('wide.png').click()
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 900 })
      await expect(picture('wide.png')).toBeVisible()
      await expect
        .poll(async () => {
          const [shown, around] = [await size('wide.png'), (await pane('wide.png').boundingBox())!]
          return shown.x >= around.x && shown.x + shown.width <= around.x + around.width && shown.width > 200
        })
        .toBe(true)
      // Its own shape.
      const shown = await size('wide.png')
      expect(shown.width / shown.height).toBeCloseTo(3, 1)
      await shots(page, `picture-wide-${width}`)
    }
    await page.setViewportSize({ width: 1440, height: 900 })

    // A tall one, such as a whole page, takes the width and scrolls, also by keyboard.
    await card('tall.png').click()
    const around = pane('tall.png').getByRole('group', { name: 'Picture' })
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 900 })
      await expect(picture('tall.png')).toHaveJSProperty('naturalWidth', 1000)
      await expect
        .poll(async () => {
          const [shown, box] = [await size('tall.png'), (await around.boundingBox())!]
          return shown.width > box.width - 48 && shown.width <= box.width && shown.height > box.height
        })
        .toBe(true)
      // It starts at its top, and all of it can be reached.
      await around.evaluate((box) => box.scrollTo(0, 0))
      expect((await size('tall.png')).y).toBeGreaterThanOrEqual((await around.boundingBox())!.y)
      await shots(page, `picture-tall-${width}`)
      await around.focus()
      await page.keyboard.press('End')
      await expect.poll(() => around.evaluate((box) => box.scrollHeight - box.clientHeight - box.scrollTop)).toBeLessThan(2)
      await page.keyboard.press('Home')
      await expect.poll(() => around.evaluate((box) => box.scrollTop)).toBe(0)
    }
    await page.setViewportSize({ width: 1440, height: 900 })

    // While a tall one is still coming, the pane says so where it can be seen. It is over the limit of
    // the thumbnail, so only the pane loads it.
    writeFileSync(join(folder, 'slow.png'), Buffer.concat([await draw(1000, 6000), Buffer.alloc(3_000_000)]))
    const network = await page.context().newCDPSession(page)
    const speed = (downloadThroughput: number) =>
      network.send('Network.emulateNetworkConditions', { offline: false, latency: 0, downloadThroughput, uploadThroughput: -1 })
    await chat.getByRole('textbox', { name: 'Message Polvo' }).fill('Here.\n\n- [slow.png](deliverables/slow.png)\n\nDone.')
    await chat.getByRole('button', { name: 'Send message' }).click()
    await speed(500_000)
    await card('slow.png').click()
    // The size of the picture is known, and the rest of it is not here yet.
    await expect(picture('slow.png')).toHaveJSProperty('naturalWidth', 1000, { timeout: 30_000 })
    await expect(picture('slow.png')).toHaveJSProperty('complete', false)
    await expect(pane('slow.png').getByText('Loading picture…')).toBeInViewport()
    await speed(-1)
    await expect(pane('slow.png').getByText('Loading picture…')).toHaveCount(0)

    // Over the limit of the thumbnail, it opens like any other.
    await card('huge.png').click()
    await expect(picture('huge.png')).toHaveJSProperty('naturalWidth', 320)

    await card('broken.png').click()
    await expect(pane('broken.png')).toContainText("This picture can't be shown")
    await expect(pane('broken.png').locator('img')).toHaveCount(0)
    await shots(page, 'picture-broken')

    await card('gone.png').click()
    await expect(page.locator('.pv-content-empty', { hasText: 'deliverables/gone.png' })).toContainText('File not found')
  } finally {
    await polvo.stop()
  }
})
