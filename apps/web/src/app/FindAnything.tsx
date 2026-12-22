import { useEffect, useRef, useState } from 'react'
import { FileTextIcon, MagnifyingGlassIcon } from '@phosphor-icons/react'
import { listTasks, searchWiki, type TaskSummary, type WikiSearchResponse } from '../api'
import { StatusIcon } from '../domains/tasks/TaskStatusMenu'
import { commentsPath, taskPath } from '../domains/tasks/useTasks'
import { Avatar } from '../shared/Avatar'
import type { Agent, Doc, Item, Open } from '../shared/model'
import { Button } from '../ui/Button'
import { Input } from '../ui/Input'

/** How many files, and how many tasks. */
const most = 8

type Hit = { kind: Item['kind'] | 'task'; id: string; title: string; detail?: string; agent?: Agent; task?: TaskSummary }
type Group = { name: string; hits: Hit[]; more?: number }

/** One search over the names of agents, tasks and files, and the text of the wiki. */
export function FindAnything({
  spaceId,
  agents,
  docs,
  open,
  openTask,
}: {
  spaceId: string
  agents: Agent[]
  docs: Doc[]
  open: Open
  openTask: (id: string) => void
}) {
  const [value, setValue] = useState('')
  const [selected, setSelected] = useState(0)
  const list = useRef<HTMLDivElement>(null)
  const query = value.trim()
  const { wiki, failed } = useWikiSearch(spaceId, query)

  const matches = (text: string) => text.toLowerCase().includes(query.toLowerCase())
  const [tasks, setTasks] = useState<TaskSummary[]>([])
  useEffect(() => {
    // Without them, their files are still found.
    listTasks(spaceId).then(setTasks, () => {})
  }, [spaceId])
  const taskFiles = new Set(tasks.flatMap(({ id }) => [taskPath(id), commentsPath(id)]))
  const files = query ? docs.filter((d) => matches(d.path) && !taskFiles.has(d.path)) : []
  const shown = files.slice(0, most)
  const foundTasks = query ? tasks.filter((task) => matches(task.title)) : []
  const groups: Group[] = [
    {
      name: 'Agents',
      hits: agents.filter((a) => matches(a.name)).map((a) => ({ kind: 'chat', id: a.id, title: a.name, agent: a })),
    },
    {
      name: 'Tasks',
      hits: foundTasks.slice(0, most).map((task) => ({ kind: 'task', id: task.id, title: task.title, task })),
      more: foundTasks.length - most,
    },
    {
      name: 'Files',
      hits: shown.map((d) => {
        const slash = d.path.lastIndexOf('/')
        return { kind: 'file', id: d.path, title: d.path.slice(slash + 1), detail: d.path.slice(0, Math.max(slash, 0)) }
      }),
      more: files.length - most,
    },
    {
      name: 'Wiki',
      hits: (wiki?.hits ?? [])
        .filter((h) => !shown.some((d) => d.path === h.path))
        .map((h) => ({
          kind: 'file',
          id: h.path,
          title: h.heading ? `${h.title} › ${h.heading}` : h.title,
          detail: h.snippet,
        })),
    },
  ]
  const filled = groups.filter((g) => g.hits.length > 0)
  const hits = groups.flatMap((g) => g.hits)
  const searching = Boolean(query) && !wiki && !failed

  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [selected])

  function choose(hit: Hit | undefined, split: boolean) {
    if (!hit) return
    if (hit.kind === 'task') openTask(hit.id)
    else open({ kind: hit.kind, id: hit.id }, split)
  }

  return (
    <div className="finder" data-testid="find-anything">
      <div className="finder-field">
        <MagnifyingGlassIcon size={20} />
        <Input
          bare
          autoFocus
          role="combobox"
          aria-label="Find anything"
          aria-expanded={hits.length > 0}
          aria-controls="finder-hits"
          aria-activedescendant={hits[selected] && `finder-hit-${selected}`}
          autoComplete="off"
          placeholder="Find anything"
          value={value}
          onChange={(e) => {
            setValue(e.target.value)
            setSelected(0)
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return
            const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
            if (step && hits.length) {
              e.preventDefault()
              setSelected((selected + step + hits.length) % hits.length)
            } else if (e.key === 'Enter') {
              e.preventDefault()
              choose(hits[selected], e.shiftKey)
            }
          }}
        />
      </div>
      <div ref={list} id="finder-hits" className="finder-hits" role="listbox" aria-label="Results">
        {filled.map((group) => (
          <div key={group.name} role="group" aria-label={group.name}>
            <strong>{group.name}</strong>
            {group.hits.map((hit) => {
              const i = hits.indexOf(hit)
              return (
                <Button
                  key={hit.id}
                  id={`finder-hit-${i}`}
                  role="option"
                  aria-selected={i === selected}
                  tabIndex={-1}
                  onPointerMove={() => setSelected(i)}
                  onClick={(e) => choose(hit, e.shiftKey)}
                >
                  {hit.agent ? (
                    <Avatar agent={hit.agent} size={24} />
                  ) : hit.task ? (
                    <StatusIcon status={hit.task.status} />
                  ) : (
                    <FileTextIcon size={20} />
                  )}
                  <span>
                    {hit.title}
                    {hit.detail && <small>{hit.detail}</small>}
                  </span>
                </Button>
              )
            })}
            {(group.more ?? 0) > 0 && <p>{group.more} more. Type more to narrow them down.</p>}
          </div>
        ))}
      </div>
      {query && (
        <p className="finder-note" role="status">
          {!hits.length && !searching && 'No results. '}
          {searching ? 'Searching the wiki…' : failed ? 'Wiki search is unavailable.' : wiki && searchNote(wiki)}
        </p>
      )}
    </div>
  )
}

function useWikiSearch(spaceId: string, query: string) {
  const [result, setResult] = useState<{ query: string; wiki?: WikiSearchResponse }>()
  useEffect(() => {
    if (!query) return
    let active = true
    const timer = window.setTimeout(() => {
      searchWiki(spaceId, query, 6).then(
        (wiki) => active && setResult({ query, wiki }),
        () => active && setResult({ query }),
      )
    }, 160)
    return () => {
      active = false
      window.clearTimeout(timer)
    }
  }, [spaceId, query])
  const current = result?.query === query ? result : undefined
  return { wiki: current?.wiki, failed: Boolean(current && !current.wiki) }
}

/** Which wiki search ran, and why it was not qmd. */
function searchNote({ backend, status }: WikiSearchResponse): string {
  if (backend === 'qmd') return 'Wiki searched by meaning.'
  switch (status) {
    case 'not_installed':
      return 'Wiki searched by words. Install semantic search in Settings › Space to search by meaning.'
    case 'installing':
      return 'Wiki searched by words while semantic search installs.'
    case 'starting':
      return 'Wiki searched by words while semantic search starts.'
    case 'failed':
      return 'Wiki searched by words: semantic search failed and starts again in a minute.'
    case 'ready':
      return 'Wiki searched by words: semantic search could not read this query.'
  }
}
