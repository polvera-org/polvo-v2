/*
 * The Polvo app, drawn in HTML: the strip, the agents, a chat with its plan, and the Files tab.
 * It plays one scenario (useSceneStep). On a narrow screen the same scene is laid out as the app
 * is on a phone: one chat, the team as a row above it and the folder as a row below.
 */
import {
  ArrowUpIcon,
  BookOpenIcon,
  CaretDownIcon,
  CaretRightIcon,
  CheckIcon,
  ClockCounterClockwiseIcon,
  CubeIcon,
  DotsThreeIcon,
  FileTextIcon,
  FolderIcon,
  FolderOpenIcon,
  GearSixIcon,
  HouseIcon,
  ListIcon,
  MagnifyingGlassIcon,
  PaperclipIcon,
  PlusIcon,
  TreeStructureIcon,
  UsersThreeIcon,
  WrenchIcon,
  XIcon,
} from '@phosphor-icons/react'
import { CAST, type AgentId } from '../cast'
import type { Content, Scenario } from '../content/en'
import { Face } from '../Face'
import { BEAT, useSceneStep, useTyped } from './useSceneStep'

type TaskState = 'queued' | 'working' | 'done'

function taskState(step: number, index: number): TaskState {
  if (step >= BEAT.firstEnd + index) return 'done'
  return step >= BEAT.firstStart + index ? 'working' : 'queued'
}

function Status({ state }: { state: TaskState }) {
  return (
    <span className="status" data-state={state}>
      {state === 'done' && <CheckIcon weight="bold" />}
    </span>
  )
}

export function ProductScene({
  scenario,
  words,
  roles,
  playing,
  still,
  compact = false,
}: {
  scenario: Scenario
  words: Content['app']
  roles: Content['roles']
  playing: boolean
  /** Show the finished scene at once, with no motion. */
  still: boolean
  /** Only the chat and the files, for a narrower slot. */
  compact?: boolean
}) {
  const step = useSceneStep(playing, still)
  const typed = useTyped(scenario.ask, step === BEAT.typing)
  const states = scenario.tasks.map((_, i) => taskState(step, i))
  const done = states.filter((s) => s === 'done').length
  const planned = step >= BEAT.plan
  const otherFolders = words.folders.filter((name) => name.toLowerCase() !== scenario.folder.toLowerCase())

  const activity = (agent: AgentId) => {
    const index = scenario.tasks.findIndex((task) => task.agent === agent)
    const state = states[index]
    if (state === 'working') return scenario.tasks[index].doing
    if (state === 'done') return scenario.tasks[index].file
    return roles[agent]
  }

  return (
    <div className="app" data-compact={compact || undefined} data-paused={!playing || undefined} data-still={still || undefined}>
      <div className="app__strip">
        <Face agent="polvo" size={24} />
        <MagnifyingGlassIcon />
        <HouseIcon />
        <span className="app__strip-on">
          <UsersThreeIcon />
        </span>
        <BookOpenIcon />
        <GearSixIcon className="app__strip-end" />
      </div>

      <div className="app__side">
        <div className="app__bar">
          <CubeIcon />
          <b>{words.space}</b>
          <CaretDownIcon className="app__caret" />
        </div>
        <div className="roster">
          <div className="roster__main">
            <Face agent="polvo" size={40} emotion={step >= BEAT.lookup && step < BEAT.summary ? 'working' : null} />
            <div>
              <b>Polvo</b>
              <span>{words.mainRole}</span>
            </div>
          </div>
          <div className="roster__chat">
            <HouseIcon weight="fill" />
            <b>{words.mainChat}</b>
            <span>{words.now}</span>
          </div>
          {scenario.tasks.map((task, i) => (
            <div className="roster__mate" key={task.agent} data-state={states[i]}>
              <Face agent={task.agent} size={30} emotion={states[i] === 'working' ? 'working' : states[i] === 'done' ? 'done' : null} />
              <div>
                <b>{CAST[task.agent].name}</b>
                <span key={states[i]} className="roster__doing">
                  {activity(task.agent)}
                </span>
              </div>
              <Status state={states[i]} />
            </div>
          ))}
        </div>
      </div>

      <div className="app__main">
        <div className="app__tabs">
          <ListIcon className="app__only-phone" />
          <div className="app__tab">
            <Face agent="polvo" size={18} />
            <b>Polvo</b>
            <XIcon />
          </div>
          <PlusIcon className="app__tab-add" />
          <DotsThreeIcon weight="bold" className="app__tabs-end" />
          <FolderIcon className="app__only-phone" />
        </div>

        <div className="app__mates">
          {scenario.tasks.map((task, i) => (
            <div className="mate-chip" key={task.agent} data-state={states[i]}>
              <Face agent={task.agent} size={22} />
              <b>{CAST[task.agent].name}</b>
              <Status state={states[i]} />
            </div>
          ))}
        </div>

        <div className="chat">
          {step >= BEAT.sent && (
            <div className="msg msg--you enter">
              <span className="msg__who">{words.you}</span>
              <p className="bubble">{scenario.ask}</p>
            </div>
          )}
          {step >= BEAT.lookup && (
            <div className="msg msg--agent enter">
              <Face agent="polvo" size={26} />
              <div className="msg__body">
                <b className="msg__who">Polvo</b>
                <p className="tool">
                  <WrenchIcon />
                  <span>{scenario.lookup}</span>
                  <i>0.4s</i>
                </p>
                {planned && <p className="enter">{scenario.reply}</p>}
                {planned && (
                  <div className="plan enter">
                    <div className="plan__head">
                      <TreeStructureIcon />
                      <b>{scenario.planFile}</b>
                      <span>{words.steps(done, scenario.tasks.length)}</span>
                    </div>
                    <div className="plan__bar">
                      <span style={{ transform: `scaleX(${done / scenario.tasks.length})` }} />
                    </div>
                    {scenario.tasks.map((task, i) => (
                      <div className="plan__step" key={task.agent} data-state={states[i]}>
                        <Status state={states[i]} />
                        <span className="plan__title">{task.title}</span>
                        <span className="plan__who">
                          <Face agent={task.agent} size={18} />
                          {CAST[task.agent].name}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
                {step >= BEAT.summary && <p className="enter">{scenario.done}</p>}
              </div>
            </div>
          )}
        </div>

        <div className="app__folder-row">
          <FolderOpenIcon />
          <b>{scenario.folder}</b>
          {scenario.tasks.map((task, i) =>
            states[i] === 'done' ? (
              <span className="file-chip enter" key={task.file}>
                {task.file.split('/').at(-1)}
              </span>
            ) : null,
          )}
        </div>

        <div className="composer" data-typing={step === BEAT.typing || undefined}>
          <p>{step === BEAT.typing ? <span className="composer__typed">{typed}</span> : <span className="composer__hint">{words.composer}</span>}</p>
          <div className="composer__row">
            <PaperclipIcon />
            <span className="composer__send" data-ready={step === BEAT.typing || undefined}>
              <ArrowUpIcon weight="bold" />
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
              <CaretRightIcon className="tree__caret" />
              <FolderIcon />
              <b>{name}</b>
            </div>
          ))}
          <div className="tree__row">
            <CaretDownIcon className="tree__caret" />
            <FolderOpenIcon />
            <b>{scenario.folder}</b>
          </div>
          {planned && <FileRow name={scenario.planFile} fresh={words.fresh} plan />}
          {scenario.tasks.map((task, i) => (states[i] === 'done' ? <FileRow key={task.file} name={task.file} fresh={words.fresh} /> : null))}
        </div>
        <div className="app__files-foot">
          <ClockCounterClockwiseIcon />
          {words.history}
        </div>
      </div>
    </div>
  )
}

function FileRow({ name, fresh, plan = false }: { name: string; fresh: string; plan?: boolean }) {
  return (
    <div className="tree__row tree__row--file enter">
      {plan ? <TreeStructureIcon /> : <FileTextIcon />}
      <span>{name}</span>
      <i>{fresh}</i>
    </div>
  )
}
