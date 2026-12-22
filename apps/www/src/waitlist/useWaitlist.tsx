/*
 * The waitlist, as one flow for the whole page. The email is step 1 and is all it takes to be on
 * the list. The other steps are optional questions, offered where the visitor signed up and saved
 * one step at a time, so someone who stops halfway still counts. The last step holds the Terms
 * tick and the newsletter choice; skipping it sends nothing and leaves what is saved as it is.
 */
import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from 'react'
import { useI18n } from '../i18n'
import { captureHidden } from './capture'
import type { SaveStep } from './client'
import { failureOf, type Failure } from './failure'
import {
  FORM,
  STEP_COUNT,
  isEmail,
  missingRequired,
  orderAll,
  skippedAnswers,
  stepAnswers,
  type Answer,
  type Answers,
  type FormOption,
} from './form'

/** Where on the site a form sits. Sent as `cta_section`. */
export type Placement = 'hero' | 'final' | 'waitlist_page'
export type Phase = 'email' | 'joined' | 'questions' | 'done'
export type ErrorKind = Exclude<Failure, 'joined' | 'held' | 'email'>

export interface Waitlist {
  phase: Phase
  /** The form the visitor signed up in: the questions are shown there. */
  origin: Placement | null
  /** The email was on the list before this visit. */
  already: boolean
  /** The visitor said "Not now" to the questions. */
  declined: boolean
  /** The questions are open in front of the visitor. Closing them part way keeps the place. */
  asking: boolean
  step: number
  answers: Answers
  order: Record<string, FormOption[]>
  busy: boolean
  error: ErrorKind | null
  invalid: ReadonlySet<string>
  trap: string
  setTrap: (value: string) => void
  set: (name: string, value: Answer) => void
  /** A click on a "Join the waitlist" link that leads to a form, such as the one in the nav. */
  arriveBy: (button: string) => void
  submitEmail: (placement: Placement) => void
  /** Opens the questions, at the first one or where the visitor left them. */
  openQuestions: () => void
  closeQuestions: () => void
  decline: () => void
  sendStep: (skip: boolean) => void
}

const Context = createContext<Waitlist | null>(null)

export function WaitlistProvider({ save, children }: { save: SaveStep; children: ReactNode }) {
  const { locale } = useI18n()
  const order = useMemo(() => orderAll(), [])
  const [phase, setPhase] = useState<Phase>('email')
  const [origin, setOrigin] = useState<Placement | null>(null)
  const [already, setAlready] = useState(false)
  const [declined, setDeclined] = useState(false)
  const [asking, setAsking] = useState(false)
  const [step, setStep] = useState(1)
  const [answers, setAnswers] = useState<Answers>({})
  const [token, setToken] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<ErrorKind | null>(null)
  const [invalid, setInvalid] = useState<ReadonlySet<string>>(new Set())
  const [trap, setTrap] = useState('')
  const arrivedBy = useRef<string | null>(null)

  const set = useCallback((name: string, value: Answer) => {
    setAnswers((prev) => ({ ...prev, [name]: value }))
    setInvalid((prev) => {
      if (!prev.has(name)) return prev
      const next = new Set(prev)
      next.delete(name)
      return next
    })
  }, [])

  function finish() {
    setAsking(false)
    setPhase('done')
  }

  async function send(at: number, values: Record<string, Answer>, placement: Placement | null) {
    if (busy) return
    setBusy(true)
    setError(null)
    const advance = () => {
      if (at === 1) {
        setOrigin(placement)
        setPhase('joined')
      } else if (at === STEP_COUNT) finish()
      else setStep(at + 1)
    }
    try {
      const hidden = captureHidden(window.location.search, document.referrer, locale)
      /* the button that brought the visitor: a landing link's `?from=`, the nav button, or the
         form itself */
      hidden.cta_section = hidden.cta_section ?? (placement === 'final' ? arrivedBy.current : null) ?? placement
      const next = await save(
        { slug: FORM.slug, step: at, answers: values, hidden, ...(FORM.honeypot ? { honeypot: { name: FORM.honeypot, value: trap } } : {}) },
        at === 1 ? null : token,
      )
      setToken(next)
      advance()
    } catch (caught) {
      const failure = failureOf(caught, at > 1 && token !== null, at)
      if (failure === 'joined') {
        setAlready(true)
        setOrigin(placement)
        setPhase('joined')
      } else if (failure === 'held') advance()
      else if (failure === 'email') setInvalid(new Set(['email']))
      else {
        if (failure === 'expired') {
          setToken(null)
          setStep(1)
          setAsking(false)
          setPhase('email')
        }
        setError(failure)
      }
    } finally {
      setBusy(false)
    }
  }

  const value: Waitlist = {
    phase,
    origin,
    already,
    declined,
    asking,
    step,
    answers,
    order,
    busy,
    error,
    invalid,
    trap,
    setTrap,
    set,
    arriveBy: (button) => {
      arrivedBy.current = button
    },
    submitEmail: (placement) => {
      const email = answers.email
      if (typeof email !== 'string' || !isEmail(email)) {
        setInvalid(new Set(['email']))
        return
      }
      void send(1, stepAnswers(1, answers), placement)
    },
    openQuestions: () => {
      setError(null)
      if (phase === 'joined') {
        setStep(2)
        setPhase('questions')
      }
      setAsking(true)
    },
    closeQuestions: () => setAsking(false),
    decline: () => setDeclined(true),
    sendStep: (skip) => {
      /* the last step holds the Terms tick, which the server requires: skipping it sends nothing */
      if (skip && step === STEP_COUNT) return finish()
      if (skip) return void send(step, skippedAnswers(step), origin)
      const missing = missingRequired(step, answers)
      if (missing.length > 0) {
        setInvalid(new Set(missing.map((f) => f.name)))
        return
      }
      void send(step, stepAnswers(step, answers), origin)
    },
  }
  return <Context.Provider value={value}>{children}</Context.Provider>
}

export function useWaitlist(): Waitlist {
  const value = useContext(Context)
  if (!value) throw new Error('useWaitlist needs a WaitlistProvider above it')
  return value
}
