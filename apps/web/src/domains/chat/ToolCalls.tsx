import { useState } from 'react'
import {
  CaretRightIcon,
  CircleNotchIcon,
  FileTextIcon,
  GlobeIcon,
  LightningIcon,
  MagnifyingGlassIcon,
  PencilSimpleIcon,
  StackIcon,
  TerminalWindowIcon,
  WrenchIcon,
  type Icon,
} from '@phosphor-icons/react'
import type { ToolRecord } from '../../api/types'
import { Button } from '../../ui/Button'
import { fadeIn } from '../../ui/enter'
import {
  commandOf,
  groupWords,
  inputLines,
  kindOf,
  pathOf,
  toolTime,
  toolWords,
  type ToolKind,
} from './toolWords'
import { ToolImages } from './ToolImages'
import './toolCalls.css'

export const TOOL_ICONS: Record<ToolKind, Icon> = {
  command: TerminalWindowIcon,
  read: FileTextIcon,
  edit: PencilSimpleIcon,
  search: MagnifyingGlassIcon,
  web: GlobeIcon,
  skill: LightningIcon,
  other: WrenchIcon,
}

/** Tool calls with nothing said between them, then the pictures they returned. Two or more calls fold into one line. */
export function ToolCalls({
  tools,
  live,
  imageSrc,
}: {
  tools: ToolRecord[]
  live: boolean
  imageSrc: (name: string) => string
}) {
  return (
    <>
      {tools.length === 1 ? <ToolRow tool={tools[0]} live={live} /> : <ToolGroup tools={tools} live={live} />}
      <ToolImages tools={tools} src={imageSrc} />
    </>
  )
}

function ToolGroup({ tools, live }: { tools: ToolRecord[]; live: boolean }) {
  const [open, setOpen] = useState(false)
  const running = live ? tools.findLast((tool) => !tool.finished_at) : undefined
  const failed = tools.filter((tool) => tool.is_error).length
  return (
    <div className="pv-tools">
      <Button className="pv-tool" aria-expanded={open} onClick={() => setOpen(!open)}>
        <StackIcon size={16} />
        <span className="pv-tool-words">{running ? toolWords(running) : groupWords(tools)}</span>
        {failed > 0 && <span className="pv-tool-failed">{failed} failed</span>}
        <span className="pv-tool-meta">
          <span className="pv-tool-steps">{tools.length} steps</span>
          {!running && <span>{toolTime(tools)}</span>}
        </span>
        <End running={!!running} />
      </Button>
      {open && (
        <div ref={fadeIn}>
          {tools.map((tool) => (
            <ToolRow key={tool.tool_call_id} tool={tool} live={live} />
          ))}
        </div>
      )}
    </div>
  )
}

function ToolRow({ tool, live }: { tool: ToolRecord; live: boolean }) {
  const [open, setOpen] = useState(false)
  const KindIcon = TOOL_ICONS[kindOf(tool)]
  return (
    <div className="pv-tools">
      <Button className="pv-tool" aria-expanded={open} onClick={() => setOpen(!open)}>
        <KindIcon size={16} />
        <span className="pv-tool-words">{toolWords(tool)}</span>
        {tool.is_error && <span className="pv-tool-failed">Failed</span>}
        <span className="pv-tool-meta">{tool.finished_at ? toolTime([tool]) : !live && 'Stopped'}</span>
        <End running={live && !tool.finished_at} />
      </Button>
      {open && <ToolDetails tool={tool} />}
    </div>
  )
}

function End({ running }: { running: boolean }) {
  if (running) return <CircleNotchIcon className="pv-tool-spin" size={12} aria-label="Running" />
  return <CaretRightIcon className="pv-tool-caret" size={12} />
}

/** What the call did: the command, the file or the fields it asked with, and what came back. */
function ToolDetails({ tool }: { tool: ToolRecord }) {
  const edit = kindOf(tool) === 'edit'
  const input = tool.input as { content?: unknown } | null
  const written = edit && typeof input?.content === 'string' ? input.content : ''
  const asked = commandOf(tool) || (edit && pathOf(tool)) || inputLines(tool.input)
  const answer = tool.is_error ? tool.output : written || tool.output
  return (
    <div ref={fadeIn} className="pv-tool-details" tabIndex={0}>
      {asked && <pre className="pv-tool-asked">{asked}</pre>}
      {answer && (
        <pre>
          {edit && !written && !tool.is_error
            ? answer.split('\n').map((line, i) => (
                <span key={i} data-change={line[0]}>
                  {line}
                  {'\n'}
                </span>
              ))
            : answer}
        </pre>
      )}
    </div>
  )
}
