import { useEffect, useRef, useState, type ReactNode } from 'react'
import { ArrowLeftIcon, CaretRightIcon, CheckIcon, CircleNotchIcon, WarningIcon } from '@phosphor-icons/react'
import { Button } from '../../../ui/Button'
import { CopyButton } from '../../../ui/CopyButton'
import { fadeIn } from '../../../ui/enter'
import type { PartState, Stage } from './steps'
import './setup.css'

/** How long nothing may come before the page says what to look at. */
const LATE_MS = 60_000

const STAGES: Record<Stage, string> = { connect: 'Connect', answer: 'Who answers', try: 'Try it' }

/** Where the setup is, and how to get to a stage that is done. */
export type Way = { stages: Stage[]; now: Stage; reached: Stage; choose: (stage: Stage) => void; close: () => void }

/** One stage of the setup. `said` is what a screen reader hears when it changes: what just arrived. */
export function Frame({
  way: { stages, now, reached, choose, close },
  title,
  lead,
  said,
  children,
}: {
  way: Way
  title: string
  lead: ReactNode
  said?: string
  children: ReactNode
}) {
  const root = useRef<HTMLDivElement>(null)
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => {
    heading.current?.focus({ preventScroll: true })
    root.current?.closest('.prefs-scroll')?.scrollTo({ top: 0 })
  }, [])
  // What had the focus can be gone when something arrives. It then goes to the part that is next, and only then.
  const focused = useRef<Element>(undefined)
  useEffect(() => {
    if (document.activeElement !== document.body || !focused.current || focused.current.isConnected) return
    focused.current = undefined
    const next = root.current?.querySelector<HTMLElement>('[aria-current="step"] h3') ?? heading.current
    next?.focus({ preventScroll: true })
  })
  return (
    <div className="extension-page setup" ref={root} onFocus={(event) => (focused.current = event.target)}>
      <div>
        <Button variant="quiet" onClick={close}>
          <ArrowLeftIcon />
          All extensions
        </Button>
      </div>
      {stages.length > 1 && (
        <ol className="setup-steps" aria-label="Steps of the setup">
          {stages.map((stage, at) => {
            const done = at < stages.indexOf(reached)
            return (
              <li key={stage} data-state={stage === now ? 'now' : done ? 'done' : 'later'}>
                <Button
                  disabled={at > stages.indexOf(reached)}
                  aria-current={stage === now ? 'step' : undefined}
                  onClick={() => choose(stage)}
                >
                  {STAGES[stage]}{' '}
                  {done && <CheckIcon aria-label="done" />}
                </Button>
              </li>
            )
          })}
        </ol>
      )}
      <header className="setup-head">
        <h2 ref={heading} tabIndex={-1}>
          {title}
        </h2>
        <p>{lead}</p>
      </header>
      {children}
      <div className="setup-said" role="status">
        {said}
      </div>
    </div>
  )
}

/** The actions of a stage. They stay in sight on a long page. */
export function Bar({
  close,
  leave = 'Finish later',
  hint,
  error,
  children,
}: {
  close?: () => void
  /** The words of the way out. */
  leave?: string
  hint?: string
  error?: string
  children?: ReactNode
}) {
  return (
    <div className="setup-bar">
      {close && (
        <Button variant="quiet" onClick={close}>
          {leave}
        </Button>
      )}
      <small className={error ? 'field-error' : undefined} role={error ? 'alert' : undefined}>
        {error ?? hint}
      </small>
      {children}
    </div>
  )
}

/** One thing to do. What is done keeps its line, and what comes later shows only its title. */
export function Part({
  n,
  state,
  title,
  aside,
  children,
}: {
  n: number
  state: PartState
  title: string
  aside?: ReactNode
  children?: ReactNode
}) {
  return (
    <li className="setup-part" data-state={state} aria-current={state === 'now' ? 'step' : undefined}>
      <span className="setup-mark" aria-hidden>
        {state === 'done' ? <CheckIcon weight="bold" /> : n}
      </span>
      <div className="setup-body">
        <div className="setup-line">
          <h3 tabIndex={-1}>
            {title}
            {state === 'done' && <span className="setup-said"> Done.</span>}
          </h3>
          {aside}
        </div>
        {state === 'now' && children}
      </div>
    </li>
  )
}

/** The words of an extension: plain text with its line breaks, and `**bold**`. */
export function Words({ text }: { text: string }) {
  return (
    <span className="setup-words">
      {text.split(/\*\*(.+?)\*\*/).map((piece, at) => (at % 2 ? <b key={at}>{piece}</b> : piece))}
    </span>
  )
}

export function Copy({ text, label }: { text: string; label: string }) {
  const source = useRef<HTMLElement>(null)
  return (
    <div className="setup-copy">
      <code ref={source} className="custom-scrollbar">
        {text}
      </code>
      <CopyButton label={label} text={() => text} source={() => source.current!} />
    </div>
  )
}

export function Fold({ title, open, children }: { title: string; open?: boolean; children: ReactNode }) {
  return (
    <details className="setup-fold" open={open}>
      <summary>
        <CaretRightIcon />
        {title}
      </summary>
      <div>{children}</div>
    </details>
  )
}

export function Live({ children }: { children: ReactNode }) {
  return (
    <div className="setup-live">
      <CircleNotchIcon className="setup-spin" aria-hidden />
      <span>{children}</span>
    </div>
  )
}

/** Waits for something from outside. After a minute it also says what can be wrong. */
export function Waiting({ words, late, onLate }: { words: string; late: ReactNode; onLate?: () => void }) {
  const [over, setOver] = useState(false)
  const told = useRef(onLate)
  told.current = onLate
  useEffect(() => {
    const timer = setTimeout(() => {
      setOver(true)
      told.current?.()
    }, LATE_MS)
    return () => clearTimeout(timer)
  }, [])
  return (
    <>
      <Live>{words}</Live>
      {over && late && (
        <div className="setup-late" ref={fadeIn}>
          {late}
        </div>
      )}
    </>
  )
}

export function Notice({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="extension-error event-changed">
      <WarningIcon size={18} aria-hidden />
      <span>{children}</span>
      {action}
    </div>
  )
}

/** Something that did not work, with the way to try it again. */
export function Failed({ children, retry }: { children: ReactNode; retry: () => void }) {
  return (
    <div className="extension-failed" role="alert">
      <p>{children}</p>
      <Button variant="quiet" onClick={retry}>
        Try again
      </Button>
    </div>
  )
}

/** The name of the browser tab, for the owner who is in the other service. */
export function useTabTitle(title: string | undefined) {
  useEffect(() => {
    if (!title) return
    const before = document.title
    document.title = `${title} · Polvo`
    return () => void (document.title = before)
  }, [title])
}
