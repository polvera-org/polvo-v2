import { execFileSync } from 'node:child_process'
import { createHmac } from 'node:crypto'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect } from '@playwright/test'
import type { Polvo } from './polvo'

/** An extension with a webhook, for the specs that need events to arrive. */
const MANIFEST = `api: 0
title: Demo
credentials: [{ key: token, label: Bot token }, { key: signing_secret, label: Signing secret }]
webhook: { signing: slack-v0, secret: signing_secret }
events:
  mention: { description: Someone mentions the bot in a channel }
  dm: { description: Someone writes a direct message to the bot }
receive: { run: [python3, receive.py] }
`
/** `receive` answers with the body of the request, so a test says what the event is. */
const RECEIVE = "import json, sys\nprint(json.load(sys.stdin)['body'])\n"

export const SIGNING_SECRET = 'made-up-signing-secret'

export function writeDemo(polvo: Polvo) {
  const dir = join(polvo.dataDir, 'extensions/demo')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'extension.yaml'), MANIFEST)
  writeFileSync(join(dir, 'receive.py'), RECEIVE)
}

/** Reads or writes the database beside the running server, and waits while the server writes. */
export const sql = (polvo: Polvo, text: string) =>
  execFileSync('sqlite3', ['-cmd', '.timeout 5000', join(polvo.dataDir, 'polvo.sqlite3'), text])

let sent = 0

/** A signed mention at the webhook of the connected demo, as a service sends it. */
export async function mention(polvo: Polvo, from: string, text: string) {
  const token = sql(polvo, 'SELECT webhook_token FROM extension_connections').toString().trim()
  const body = JSON.stringify({ event: 'demo.mention', id: `E${++sent}`, conversation: from, from, text, data: {} })
  const time = Math.floor(Date.now() / 1000)
  const signature = createHmac('sha256', SIGNING_SECRET).update(`v0:${time}:${body}`).digest('hex')
  const answer = await fetch(`${polvo.url}/webhooks/${token}`, {
    method: 'POST',
    headers: { 'x-slack-request-timestamp': `${time}`, 'x-slack-signature': `v0=${signature}` },
    body,
  })
  expect(answer.status).toBe(200)
}
