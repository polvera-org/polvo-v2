import { spawn } from 'node:child_process'
import process from 'node:process'

const extraServerArgs = process.argv.slice(2)

const server = spawn(
  'cargo',
  [
    'run',
    '-p',
    'polvo',
    '--',
    'serve',
    '--dev',
    '--port',
    process.env.POLVO_PORT ?? '4141',
    '--runtime',
    process.env.POLVO_RUNTIME ?? 'scripted',
    ...extraServerArgs,
  ],
  { stdio: 'inherit' },
)

const web = spawn('npm', ['run', 'dev'], {
  stdio: 'inherit',
  shell: process.platform === 'win32',
})

let shuttingDown = false
function shutdown(code = 0) {
  if (shuttingDown) return
  shuttingDown = true
  server.kill('SIGINT')
  web.kill('SIGINT')
  setTimeout(() => process.exit(code), 300)
}

process.on('SIGINT', () => shutdown(0))
process.on('SIGTERM', () => shutdown(0))

server.on('exit', (code) => {
  if (!shuttingDown) shutdown(code ?? 1)
})
web.on('exit', (code) => {
  if (!shuttingDown) shutdown(code ?? 1)
})
