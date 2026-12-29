// Stands in for the adapter of Claude Code in a real sandbox. It keeps its session in the Claude
// folder, and says what it finds there. A turn that starts with `first-token` ends without a sign-in.
const fs = require('fs')
const { execSync, spawn } = require('child_process')
const lines = require('readline').createInterface({ input: process.stdin })
const send = (message) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...message }) + '\n')
const token = process.env.CLAUDE_CODE_OAUTH_TOKEN ?? 'none'
const session = process.env.CLAUDE_CONFIG_DIR + '/session'
const wait = (ms) => new Promise((done) => setTimeout(done, ms))

const others = () => execSync("cat /proc/[0-9]*/cmdline 2>/dev/null | tr '\\0' '\\n' | grep -c '[w]ork that stays' || true").toString().trim()

const answers = {
  initialize: () => ({ protocolVersion: 1 }),
  'session/new': () => (fs.writeFileSync(session, 'here'), { sessionId: 'here' }),
  'session/load': () => ({ at: fs.readFileSync(session, 'utf8') }),
  'session/prompt': async ({ prompt }) => {
    const text = prompt.at(-1).text.split('\n').at(-1)
    if (text !== 'Go on.') fs.appendFileSync('/tmp/work', 'done ')
    const files = fs.readdirSync(process.env.CLAUDE_CONFIG_DIR).sort()
    const work = fs.existsSync('/tmp/work') ? fs.readFileSync('/tmp/work', 'utf8').trim() : ''
    const said = JSON.stringify({ text, token: token.replace('-token', ''), files, work, others: others() })
    const content = { type: 'text', text: said }
    send({ method: 'session/update', params: { update: { sessionUpdate: 'agent_message_chunk', messageId: text, content } } })
    if (token === 'first-token') {
      spawn('sh', ['-c', 'sleep 300; : work that stays'], { stdio: 'ignore' })
      // Until less than five minutes of the token are left.
      await wait(12_000)
      if (others() !== '1') throw new Error('the work that stays is not there')
      throw Object.assign(new Error('Authentication required'), { code: -32000 })
    }
    return { stopReason: 'end_turn' }
  },
}

lines.on('line', async (line) => {
  const { id, method, params } = JSON.parse(line)
  try {
    send({ id, result: (await answers[method]?.(params)) ?? {} })
  } catch (error) {
    send({ id, error: { code: error.code === -32000 ? -32000 : -32002, message: error.message } })
  }
})
lines.on('close', () => process.exit())
