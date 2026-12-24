import type { ToolRecord } from '../../api/types'

/** What kind of work a tool call is. It picks the icon and the words. */
export type ToolKind = 'command' | 'read' | 'edit' | 'search' | 'web' | 'skill' | 'other'

/** The tools of every harness, and the kinds that ACP agents give instead of a name. */
const KINDS: Record<string, ToolKind> = {
  bash: 'command',
  bashoutput: 'command',
  killshell: 'command',
  execute: 'command',
  process_start: 'command',
  process_poll: 'command',
  process_stdin: 'command',
  process_kill: 'command',
  process_list: 'command',
  read: 'read',
  file_read: 'read',
  edit: 'edit',
  multiedit: 'edit',
  write: 'edit',
  notebookedit: 'edit',
  file_edit: 'edit',
  file_write: 'edit',
  search: 'search',
  grep: 'search',
  glob: 'search',
  ls: 'search',
  list_dir: 'search',
  tool_search: 'other',
  fetch: 'web',
  webfetch: 'web',
  websearch: 'web',
  skill: 'skill',
}

/** `mcp__polvo__wiki_search` and `wiki_search` are the same tool. */
const bareName = (tool: ToolRecord) => tool.name.replace(/^mcp__.+?__/, '')

export const kindOf = (tool: ToolRecord): ToolKind => KINDS[bareName(tool).toLowerCase()] ?? 'other'

/** The first of these fields of the input that has text. */
function field(tool: ToolRecord, ...keys: string[]): string {
  const input = (tool.input ?? {}) as Record<string, unknown>
  const value = keys.map((key) => input[key]).find((v) => typeof v === 'string' && v.trim())
  return typeof value === 'string' ? value.trim() : ''
}

export const pathOf = (tool: ToolRecord) => field(tool, 'path', 'file_path', 'notebook_path')
export const commandOf = (tool: ToolRecord) => field(tool, 'command')
export const fileName = (path: string) => path.split('/').filter(Boolean).at(-1) ?? path
const capital = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)
const shorten = (text: string, max: number) => (text.length > max ? `${text.slice(0, max - 1)}…` : text)

/** Commands that agents run often, by what they are for. The first match wins. */
const COMMANDS: [RegExp, string][] = [
  [/\b(vitest|jest|pytest|cargo test|(npm|pnpm|yarn|bun) (run )?test)\b/, 'Running the tests'],
  [/\b(cargo|npm|pnpm|yarn|bun) (run )?build\b/, 'Building it'],
  [/\b(npm|pnpm|yarn|bun|pip|cargo) (install|add|ci)\b/, 'Installing what it needs'],
  [/\bgit commit\b/, 'Saving its changes'],
  [/\bgit (status|diff|log|show)\b/, 'Checking what changed'],
  [/^(ls|tree|find|fd)\b/, 'Looking through the files'],
  [/^(cat|head|tail|less|wc)\b/, 'Reading a file'],
  [/^(grep|rg)\b/, 'Searching the files'],
  [/^(curl|wget)\b/, 'Fetching something from the web'],
]

/** One tool call in plain words, such as "Reading index.md". */
export function toolWords(tool: ToolRecord): string {
  const described = capital(shorten(field(tool, 'description').split('\n')[0], 80))
  const path = pathOf(tool)
  const query = shorten(field(tool, 'pattern', 'query'), 40)
  switch (kindOf(tool)) {
    case 'command': {
      if (described) return described
      return COMMANDS.find(([pattern]) => pattern.test(commandOf(tool)))?.[1] ?? 'Running a command'
    }
    case 'read':
      return path ? `Reading ${fileName(path)}` : described || 'Reading a file'
    case 'edit':
      return path ? `Writing ${fileName(path)}` : described || 'Writing a file'
    case 'search':
      if (query) return `Searching the files for “${query}”`
      return path ? `Looking in ${fileName(path)}` : described || 'Looking through the files'
    case 'web': {
      if (query) return `Searching the web for “${query}”`
      const url = field(tool, 'url')
      return URL.canParse(url) ? `Reading ${new URL(url).hostname}` : described || 'Using the web'
    }
    case 'skill': {
      const skill = field(tool, 'skill')
      return skill ? `Using its skill ${skill}` : described || 'Using a skill'
    }
    case 'other': {
      if (bareName(tool) === 'wiki_search') return query ? `Searching the wiki for “${query}”` : 'Searching the wiki'
      const name = bareName(tool).replace(/^file_/, '').replace(/[_-]+/g, ' ')
      return described || `${capital(name)} ${fileName(path)}`.trim()
    }
  }
}

const count = (n: number, one: string, many: string) => (n === 1 ? one : `${n} ${many}`)

function kindWords(kind: ToolKind, tools: ToolRecord[]): string {
  const n = tools.length
  const files = new Set(tools.map((tool) => pathOf(tool) || tool.tool_call_id)).size
  switch (kind) {
    case 'command':
      return `ran ${count(n, 'a command', 'commands')}`
    case 'read':
      return `read ${count(files, 'a file', 'files')}`
    case 'edit':
      return `wrote ${count(files, 'a file', 'files')}`
    case 'search':
      return n === 1 ? 'looked through the files' : `looked through the files ${n} times`
    case 'web':
      return n === 1 ? 'used the web' : `used the web ${n} times`
    case 'skill':
      return `used ${count(n, 'a skill', 'skills')}`
    case 'other':
      return `used ${count(n, 'a tool', 'tools')}`
  }
}

/** Several calls in one line, such as "Ran 5 commands, read a file". */
export function groupWords(tools: ToolRecord[]): string {
  const kinds = [...new Set(tools.map(kindOf))]
  return capital(kinds.map((kind) => kindWords(kind, tools.filter((t) => kindOf(t) === kind))).join(', '))
}

/** `<0.1s`, `4.2s`, `13s`, `2m 14s`, or `1h 5m`. */
export function took(ms: number): string {
  if (ms < 100) return '<0.1s'
  if (ms < 10_000) return `${(ms / 1000).toFixed(1).replace('.0', '')}s`
  const seconds = Math.round(ms / 1000)
  if (seconds < 60) return `${seconds}s`
  const minutes = Math.floor(seconds / 60)
  return minutes < 60 ? `${minutes}m ${seconds % 60}s` : `${Math.floor(minutes / 60)}h ${minutes % 60}m`
}

/** How long the calls took from the first start to the last end, such as "13s". */
export function toolTime(tools: ToolRecord[]): string {
  const ends = tools.flatMap((tool) => (tool.finished_at ? [Date.parse(tool.finished_at)] : []))
  if (!ends.length) return ''
  return took(Math.max(...ends) - Math.min(...tools.map((tool) => Date.parse(tool.started_at))))
}

/** The input as lines to read, such as "query: invoices". */
export function inputLines(input: unknown): string {
  if (input === null || input === undefined) return ''
  if (typeof input !== 'object') return String(input)
  return Object.entries(input)
    .map(([key, value]) => {
      const text = inputLines(value)
      const label = Array.isArray(input) ? '-' : `${key.replaceAll('_', ' ')}:`
      return text.includes('\n') ? `${label}\n${text.replace(/^/gm, '  ')}` : `${label} ${text}`
    })
    .join('\n')
}
