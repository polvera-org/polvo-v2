import { ArrowRightIcon, CheckIcon } from '@phosphor-icons/react'
import { useEffect, useId, useRef, type FormEvent, type ReactNode } from 'react'
import { useI18n } from '../i18n'
import { FORM, STEP_COUNT, toggleMulti, visibleFields, type Answer, type FormField, type FormOption } from './form'
import { useWaitlist, type Placement } from './useWaitlist'

/** The waitlist where it sits on the page: the email form, then what follows from it. */
export function Waitlist({ placement, autoFocus = false }: { placement: Placement; autoFocus?: boolean }) {
  const w = useWaitlist()
  if (w.phase === 'email') return <EmailForm placement={placement} autoFocus={autoFocus} />
  /* the questions stay where the visitor signed up; the other form only confirms */
  if (w.origin !== placement) return <Joined brief />
  if (w.phase === 'questions') return <Questions />
  return <Joined />
}

/** The honeypot: off screen and out of the tab order, a plain input on purpose, nobody sees it. */
function Trap({ name, value, onChange }: { name: string; value: string; onChange: (v: string) => void }) {
  return (
    <input
      className="wl-trap"
      type="text"
      name={name}
      tabIndex={-1}
      autoComplete="off"
      aria-hidden="true"
      value={value}
      onChange={(e) => onChange(e.target.value)}
    />
  )
}

function EmailForm({ placement, autoFocus }: { placement: Placement; autoFocus: boolean }) {
  const { t } = useI18n()
  const w = useWaitlist()
  const id = useId()
  const input = useRef<HTMLInputElement>(null)
  const bad = w.invalid.has('email')
  const email = typeof w.answers.email === 'string' ? w.answers.email : ''
  const words = t.waitlist
  useEffect(() => {
    if (bad) input.current?.focus()
  }, [bad])
  function submit(event: FormEvent) {
    event.preventDefault()
    w.submitEmail(placement)
  }
  return (
    <form className="join" id={`join-${placement}`} noValidate onSubmit={submit}>
      <Trap name={FORM.honeypot ?? "_gotcha"} value={w.trap} onChange={w.setTrap} />
      <div className="join__row" data-invalid={bad || undefined}>
        <label className="sr-only" htmlFor={id}>
          {words.emailLabel}
        </label>
        <input
          ref={input}
          id={id}
          className="join__input"
          type="email"
          name="email"
          autoComplete="email"
          inputMode="email"
          autoCapitalize="none"
          spellCheck={false}
          required
          autoFocus={autoFocus}
          placeholder={words.emailPlaceholder}
          aria-invalid={bad || undefined}
          aria-describedby={`${id}-note`}
          value={email}
          onChange={(e) => w.set('email', e.target.value)}
        />
        <button className="button button--primary join__button" type="submit" disabled={w.busy}>
          {w.busy ? words.joining : words.join}
          {!w.busy && <ArrowRightIcon aria-hidden="true" weight="bold" />}
        </button>
      </div>
      <div id={`${id}-note`} className="join__note">
        {bad ? (
          <p className="wl-error" role="alert">
            {words.emailInvalid}
          </p>
        ) : w.error ? (
          <p className="wl-error" role="alert">
            {words[w.error]}
          </p>
        ) : (
          <p>
            {words.consent.before}
            <a href="/terms">{words.consent.terms}</a>
            {words.consent.between}
            <a href="/privacy">{words.consent.privacy}</a>
            {words.consent.after}
          </p>
        )}
      </div>
    </form>
  )
}

/** Takes the focus when it appears, so a screen reader hears what just happened. */
function Announced({ children, className }: { children: ReactNode; className: string }) {
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => heading.current?.focus({ preventScroll: true }), [])
  return (
    <h3 ref={heading} tabIndex={-1} className={className}>
      {children}
    </h3>
  )
}

function Joined({ brief = false }: { brief?: boolean }) {
  const { t } = useI18n()
  const w = useWaitlist()
  const words = t.waitlist
  const email = String(w.answers.email ?? '').trim()
  const done = w.phase === 'done'
  const title = done ? words.doneTitle : w.already ? words.alreadyTitle : words.joinedTitle
  const text = done ? words.doneText : w.already ? words.alreadyText(email) : words.joinedText(email)
  const offer = !brief && !done && !w.already && !w.declined
  return (
    <div className="wl-card wl-card--joined" role="status">
      <span className="wl-check" aria-hidden="true">
        <CheckIcon weight="bold" />
      </span>
      <div className="wl-card__body">
        {brief ? <h3 className="wl-card__title">{title}</h3> : <Announced className="wl-card__title">{title}</Announced>}
        <p className="wl-card__text">{text}</p>
        {offer && (
          <>
            <p className="wl-card__offer">{words.offer}</p>
            <div className="wl-actions">
              <button type="button" className="button button--primary" onClick={w.startQuestions}>
                {words.answer}
              </button>
              <button type="button" className="button button--ghost" onClick={w.decline}>
                {words.notNow}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  )
}

function Questions() {
  const { t } = useI18n()
  const w = useWaitlist()
  const words = t.waitlist
  const fields = visibleFields(w.step, w.answers)
  const last = w.step === STEP_COUNT
  const progress = words.progress(w.step - 1, STEP_COUNT - 1)
  function submit(event: FormEvent) {
    event.preventDefault()
    w.sendStep(false)
  }
  return (
    <form className="wl-card wl-card--questions" noValidate onSubmit={submit}>
      <div className="wl-progress">
        <span aria-live="polite">{progress}</span>
        <span
          className="wl-progress__bar"
          role="progressbar"
          aria-label={progress}
          aria-valuemin={1}
          aria-valuemax={STEP_COUNT - 1}
          aria-valuenow={w.step - 1}
        >
          <span style={{ transform: `scaleX(${(w.step - 1) / (STEP_COUNT - 1)})` }} />
        </span>
      </div>
      <Announced key={w.step} className="wl-card__title">
        {words.stepTitles[w.step]}
      </Announced>
      <div className="wl-fields" key={`fields-${w.step}`}>
        {fields.map((field) => (
          <Field key={field.name} field={field} />
        ))}
      </div>
      {w.error && (
        <p className="wl-error" role="alert">
          {words[w.error]}
        </p>
      )}
      <div className="wl-actions wl-actions--end">
        {!last && (
          <button type="button" className="button button--ghost" disabled={w.busy} onClick={() => w.sendStep(true)}>
            {words.skip}
          </button>
        )}
        <button type="submit" className="button button--primary" disabled={w.busy}>
          {w.busy ? words.saving : last ? words.finish : words.next}
        </button>
      </div>
    </form>
  )
}

function Field({ field }: { field: FormField }) {
  const { t } = useI18n()
  const w = useWaitlist()
  const id = useId()
  const words = t.waitlist
  const copy = words.fields[field.name] ?? { label: field.label }
  const value = w.answers[field.name]
  const bad = w.invalid.has(field.name)
  switch (field.type) {
    case 'checkbox':
      return (
        <div className="wl-field">
          <label className="wl-tick" data-invalid={bad || undefined}>
            <input
              type="checkbox"
              name={field.name}
              checked={value === true}
              aria-invalid={bad || undefined}
              onChange={(e) => w.set(field.name, e.target.checked)}
            />
            <span className="wl-tick__box" aria-hidden="true">
              <CheckIcon weight="bold" />
            </span>
            <span>{copy.label}</span>
          </label>
          {field.name === 'terms' && (
            <p className="wl-links">
              <a href="/terms" target="_blank" rel="noopener">
                {words.termsLink}
              </a>
              {' · '}
              <a href="/privacy" target="_blank" rel="noopener">
                {words.privacyLink}
              </a>
            </p>
          )}
          {bad && (
            <p className="wl-error" role="alert">
              {words.termsRequired}
            </p>
          )}
        </div>
      )
    case 'select':
    case 'multi':
      return <Choices field={field} label={copy.label} help={copy.help} options={w.order[field.name] ?? []} labels={copy.options ?? {}} value={value} />
    default:
      return (
        <div className="wl-field">
          <label className="wl-label" htmlFor={id}>
            {copy.label} <span className="wl-optional">{words.optional}</span>
          </label>
          <input
            id={id}
            className="wl-input"
            type="text"
            name={field.name}
            maxLength={field.maxLength}
            placeholder={copy.placeholder}
            value={typeof value === 'string' ? value : ''}
            onChange={(e) => w.set(field.name, e.target.value)}
          />
        </div>
      )
  }
}

/**
 * Options to tap. Each is a toggle button (`aria-pressed`) in a labelled group, so Tab walks them
 * and Space or Enter picks one.
 */
function Choices(p: { field: FormField; label: string; help?: string; options: FormOption[]; labels: Record<string, string>; value: Answer | undefined }) {
  const w = useWaitlist()
  const id = useId()
  const multi = p.field.type === 'multi'
  const picked = multi && Array.isArray(p.value) ? p.value : []
  const full = multi && p.field.max !== undefined && picked.length >= p.field.max
  return (
    <div className="wl-field" role="group" aria-labelledby={id}>
      <p id={id} className="wl-label">
        {p.label}
        {p.help ? <span className="wl-optional"> {p.help}</span> : null}
      </p>
      <div className="wl-choices">
        {p.options.map((option) => {
          const on = multi ? picked.includes(option.value) : p.value === option.value
          const blocked = full && !on && !(p.field.exclusive ?? []).includes(option.value)
          return (
            <button
              key={option.value}
              type="button"
              className="wl-choice"
              aria-pressed={on}
              aria-disabled={blocked || undefined}
              onClick={() => w.set(p.field.name, multi ? toggleMulti(p.field, picked, option.value) : on ? null : option.value)}
            >
              {p.labels[option.value] ?? option.label}
            </button>
          )
        })}
      </div>
    </div>
  )
}
