import { lazy, Suspense, useEffect, useId, useRef, type FormEvent } from 'react'
import { useI18n } from '../i18n'
import { Icon } from '../Icon'
import { Announced } from './Announced'
import { FORM } from './form'
import { useWaitlist, type Placement } from './useWaitlist'

/* the optional questions are their own file to download: most visitors never open them */
const loadQuestions = () => import('./Questions')
const Questions = lazy(loadQuestions)

/**
 * The waitlist where it sits on the page: the email form, then what follows from it. The optional
 * questions open in a dialog over the page, so they never push the page around; on /waitlist,
 * which is nothing but the form, they are `inline`.
 */
export function Waitlist({ placement, inline = false, autoFocus = false }: { placement: Placement; inline?: boolean; autoFocus?: boolean }) {
  const w = useWaitlist()
  if (w.phase === 'email') return <EmailForm placement={placement} autoFocus={autoFocus} />
  /* the questions belong to the form the visitor signed up in; the other one only confirms */
  if (w.origin !== placement) return <Joined brief />
  if (w.asking && inline) {
    return (
      <Suspense fallback={<Joined />}>
        <Questions inline />
      </Suspense>
    )
  }
  return (
    <>
      <Joined />
      {w.asking && (
        <Suspense fallback={null}>
          <Questions />
        </Suspense>
      )}
    </>
  )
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
  const { t, href } = useI18n()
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
    void loadQuestions()
    w.submitEmail(placement)
  }
  return (
    <form className="join" id={`join-${placement}`} noValidate onSubmit={submit}>
      <Trap name={FORM.honeypot ?? '_gotcha'} value={w.trap} onChange={w.setTrap} />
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
          enterKeyHint="send"
          autoCapitalize="none"
          spellCheck={false}
          maxLength={254}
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
          {!w.busy && <Icon name="arrowRight" />}
        </button>
      </div>
      <noscript>
        <p className="join__needs-script">{words.needsScript}</p>
      </noscript>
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

function Joined({ brief = false }: { brief?: boolean }) {
  const { t } = useI18n()
  const w = useWaitlist()
  const words = t.waitlist
  const email = String(w.answers.email ?? '').trim()
  const done = w.phase === 'done'
  const title = done ? words.doneTitle : w.already ? words.alreadyTitle : words.joinedTitle
  const text = done ? words.doneText : w.already ? words.alreadyText(email) : words.joinedText(email)
  /* part way through the questions and closed: one button leads back in */
  const resume = !brief && w.phase === 'questions'
  const offer = !brief && w.phase === 'joined' && !w.already && !w.declined
  return (
    <div className="wl-card wl-card--joined" role="status">
      <span className="wl-check" aria-hidden="true">
        <Icon name="check" />
      </span>
      <div className="wl-card__body">
        {brief ? (
          <h3 className="wl-card__title">{title}</h3>
        ) : (
          <Announced key={title} className="wl-card__title">
            {title}
          </Announced>
        )}
        <p className="wl-card__text">{text}</p>
        {offer && <p className="wl-card__offer">{words.offer}</p>}
        {(offer || resume) && (
          <div className="wl-actions">
            <button type="button" className="button button--primary" onClick={w.openQuestions}>
              {resume ? words.resume : words.answer}
            </button>
            {offer && (
              <button type="button" className="button button--ghost" onClick={w.decline}>
                {words.notNow}
              </button>
            )}
          </div>
        )}
      </div>
    </div>
  )
}
