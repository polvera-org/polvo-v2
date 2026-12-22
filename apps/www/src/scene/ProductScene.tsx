/*
 * The Polvo app, drawn in HTML and in the app's own words: a chat with the main agent, the
 * teammates and their status, the plan, the Files tab, and at the end one file open beside the
 * chat. It plays one job (useSceneStep). In a narrow frame the same scene is laid out as the app
 * is on a phone: the folder is a row above the box you type in, and the file opens as a sheet.
 */
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { CAST } from '../cast'
import type { Content, Scenario } from '../content/en'
import { Face } from '../Face'
import { Icon } from '../Icon'
import { BEAT, LAST_BEAT, useSceneStep, useTyped } from './useSceneStep'

type TaskState = 'idle' | 'working' | 'ready'

/** Tasks start together unless one `waits` for those before it. */
function taskState(step: number, index: number, waits: boolean): TaskState {
  if (step >= BEAT.firstDone + index) return 'ready'
  return step >= (waits ? BEAT.start + index : BEAT.start) ? 'working' : 'idle'
}

/**
 * How far the chat has moved up to keep its newest line in view, and whether the first request
 * has left the top. Measured, so the chat slides rather than jumps as lines arrive.
 */
function useChatShift(step: number) {
  const chat = useRef<HTMLDivElement>(null)
  const flow = useRef<HTMLDivElement>(null)
  const [shift, setShift] = useState(0)
  useLayoutEffect(() => {
    const box = chat.current
    const lines = flow.current
    if (!box || !lines) return
    const measure = () => setShift(Math.max(0, lines.offsetHeight - box.clientHeight))
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(box)
    observer.observe(lines)
    return () => observer.disconnect()
  }, [step])
  return { chat, flow, shift }
}

export function ProductScene({
  scenario,
  words,
  first,
  playing,
  onEnd,
}: {
  scenario: Scenario
  words: Content['app']
  /** The beat to open on: 0 to play, the last to show the finished scene. */
  first: number
  playing: boolean
  onEnd?: () => void
}) {
  const step = useSceneStep(first, playing)
  const typed = useTyped(scenario.ask, step === BEAT.typing)
  const { chat, flow, shift } = useChatShift(step)
  const states = scenario.tasks.map((task, i) => taskState(step, i, task.waits === true))
  const ready = states.filter((s) => s === 'ready').length
  const percent = Math.round((ready / scenario.tasks.length) * 100)
  const agents = new Set(scenario.tasks.map((task) => task.agent)).size
  const started = step >= BEAT.start
  const opened = step >= BEAT.result
  const otherFolders = words.folders.filter((name) => name.toLowerCase() !== scenario.folder.toLowerCase())
  const still = first === LAST_BEAT

  useEffect(() => {
    if (step === LAST_BEAT && !still) onEnd?.()
  }, [step, still, onEnd])

  return (
    <div className="app" data-paused={!playing || undefined} data-still={still || undefined} data-opened={opened || undefined}>
      <div className="app__main">
        <div className="app__tabs">
          <Icon name="menu" className="app__only-narrow" />
          <div className="app__tab">
            <Face agent="polvo" size={18} />
            <b>Polvo</b>
            <Icon name="close" />
          </div>
          <Icon name="plus" />
          <Icon name="dots" className="app__tabs-end" />
        </div>

        <div className="app__mates">
          {scenario.tasks.map((task, i) => (
            <div className="mate" key={task.agent} data-state={states[i]}>
              <Face agent={task.agent} size={22} emotion={states[i] === 'working' ? 'working' : states[i] === 'ready' ? 'done' : null} />
              <b>{CAST[task.agent].name}</b>
              <span className="mate__status">
                <i />
                <span key={states[i]}>{words.status[states[i]]}</span>
              </span>
            </div>
          ))}
        </div>

        <div className="app__chat">
          <p className="chat-pin" data-on={shift > 40 || undefined}>
            <b>{words.you}</b>
            <span>{scenario.ask}</span>
          </p>
          <div className="chat" ref={chat} data-shifted={shift > 0 || undefined}>
            {step < BEAT.sent && (
              <div className="chat__hello">
                <Face agent="polvo" size={56} emotion="hello" />
              </div>
            )}
            <div className="chat__flow" ref={flow} style={{ transform: `translateY(${-shift}px)` }}>
              {step >= BEAT.sent && (
                <div className="msg msg--you enter">
                  <p className="bubble">{scenario.ask}</p>
                </div>
              )}
              {step >= BEAT.lookup && (
                <div className="msg msg--agent enter">
                  <Face agent="polvo" size={26} emotion={step < BEAT.plan ? 'working' : null} />
                  <div className="msg__body">
                    <b className="msg__who">Polvo</b>
                    <p className="tool">
                      <Icon name="wrench" />
                      <span>{scenario.lookup}</span>
                    </p>
                    {step >= BEAT.plan && (
                      <div className="proposal enter">
                        <p>{scenario.plan}</p>
                        <ol>
                          {scenario.tasks.map((task) => (
                            <li key={task.agent}>
                              {task.title} · <b>{CAST[task.agent].name}</b>
                            </li>
                          ))}
                        </ol>
                        <p>{words.ask}</p>
                      </div>
                    )}
                  </div>
                </div>
              )}
              {step >= BEAT.go && (
                <div className="msg msg--you enter">
                  <p className="bubble">{words.go}</p>
                </div>
              )}
              {started && (
                <div className="msg msg--agent enter">
                  <Face agent="polvo" size={26} emotion={step < BEAT.summary ? 'working' : 'done'} />
                  <div className="msg__body">
                    <b className="msg__who">Polvo</b>
                    <div className="plan">
                      <Icon name="plan" className="plan__icon" />
                      <div className="plan__text">
                        <b>{scenario.planFile}</b>
                        <span>{words.planMeta(scenario.tasks.length, agents, percent)}</span>
                      </div>
                      <span className="plan__view">{words.viewPlan}</span>
                      <div className="plan__bar">
                        <span style={{ transform: `scaleX(${ready / scenario.tasks.length})` }} />
                      </div>
                    </div>
                    {step >= BEAT.summary && <p className="enter">{scenario.done}</p>}
                  </div>
                </div>
              )}
            </div>
          </div>
        </div>

        <div className="app__folder-row">
          <Icon name="folderOpen" />
          <b>{scenario.folder}</b>
          <div>
            {scenario.tasks.map((task, i) =>
              states[i] === 'ready' ? (
                <span className="file-chip enter" key={task.file} data-open={(opened && task.file === scenario.result.file) || undefined}>
                  {task.file.split('/').at(-1)}
                </span>
              ) : null,
            )}
          </div>
        </div>

        <div className="composer" data-typing={step === BEAT.typing || undefined}>
          <p>{step === BEAT.typing ? <span className="composer__typed">{typed}</span> : <span className="composer__hint">{words.composer}</span>}</p>
          <div className="composer__row">
            <Icon name="paperclip" />
            <span className="composer__send" data-ready={step === BEAT.typing || undefined}>
              <Icon name="arrowUp" />
            </span>
          </div>
        </div>
      </div>

      <div className="app__files">
        <div className="app__bar">
          <b>{words.files}</b>
        </div>
        <div className="tree">
          {otherFolders.map((name) => (
            <div className="tree__row" key={name}>
              <Icon name="caretRight" className="tree__caret" />
              <Icon name="folder" />
              <b>{name}</b>
            </div>
          ))}
          <div className="tree__row">
            <Icon name="caretDown" className="tree__caret" />
            <Icon name="folderOpen" />
            <b>{scenario.folder}</b>
          </div>
          {started && <FileRow name={scenario.planFile} plan />}
          {scenario.tasks.map((task, i) =>
            states[i] === 'ready' ? <FileRow key={task.file} name={task.file} open={opened && task.file === scenario.result.file} /> : null,
          )}
        </div>
        <div className="app__files-foot">
          <Icon name="history" />
          {words.history}
        </div>
      </div>

      {opened && (
        <div className="app__doc">
          <div className="app__bar">
            <Icon name="file" />
            <b>{scenario.result.file}</b>
            <Icon name="close" className="app__bar-end" />
          </div>
          <div className="doc-text">
            {scenario.result.lines.map((line) =>
              line.startsWith('# ') ? (
                <p key={line} className="doc-text__h1">
                  {line.slice(2)}
                </p>
              ) : line.startsWith('## ') ? (
                <p key={line} className="doc-text__h2">
                  {line.slice(3)}
                </p>
              ) : line.startsWith('- ') ? (
                <p key={line} className="doc-text__li">
                  {line.slice(2)}
                </p>
              ) : (
                <p key={line}>{line}</p>
              ),
            )}
          </div>
        </div>
      )}
    </div>
  )
}

function FileRow({ name, plan = false, open = false }: { name: string; plan?: boolean; open?: boolean }) {
  return (
    <div className="tree__row tree__row--file enter" data-open={open || undefined}>
      <Icon name={plan ? 'plan' : 'file'} />
      <span>{name}</span>
    </div>
  )
}
