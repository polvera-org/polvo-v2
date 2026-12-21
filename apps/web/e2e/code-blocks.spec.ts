import { expect, test } from '@playwright/test'
import { shots, signIn, startPolvo } from './polvo'

const LINE = `docker run --rm ${'--volume /home/ubuntu/projects:/projects '.repeat(6)}image`
const LONG = 'a_very_long_name_without_a_break_'.repeat(8)

test('on a phone wide text stays inside its message, and code can be copied', async ({ page, context }) => {
  const polvo = await startPolvo(4237, 40, '--dev-space', 's1')
  try {
    await page.setViewportSize({ width: 390, height: 844 })
    await signIn(page, polvo)
    const chat = page.getByRole('region', { name: 'Chat with Polvo' })
    const texts = [
      `\n\n\`\`\`bash\n${LINE}\n\`\`\`\n`,
      `\n\n- Run this:\n\n  \`\`\`bash\n  ${LINE}\n  \`\`\`\n`,
      `\n\n> \`\`\`\n> ${LINE}\n> \`\`\`\n`,
      `\n\n- \`${LONG}\`\n`,
      `\n\n## ${LONG}\n`,
      `\n\n> ${LONG}\n`,
      `\n\n| a | b |\n|---|---|\n| ${LINE} | ${LONG} |\n`,
      `\n\n1. x\n\n   | a | b |\n   |---|---|\n   | ${LINE} | b |\n`,
    ]
    const scroll = chat.locator('.pv-content-scroll')
    for (const [index, text] of texts.entries()) {
      await chat.getByRole('textbox').fill(`Look:${text}\nDone`)
      await chat.getByRole('button', { name: 'Send message' }).click()
      await expect(chat.getByText('Scripted reply complete')).toHaveCount(index + 1)
      expect(await scroll.evaluate((box) => box.scrollWidth - box.clientWidth), text).toBe(0)
    }

    const block = chat.locator('.pv-code-block').first()
    await context.grantPermissions(['clipboard-read', 'clipboard-write'])
    await block.getByRole('button', { name: 'Copy code' }).click()
    await expect(block.getByRole('button', { name: 'Copied' })).toBeVisible()
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(LINE)
    await shots(page, 'code')
  } finally {
    await polvo.stop()
  }
})
