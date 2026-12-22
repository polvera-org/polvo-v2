/*
 * The optional questions, one step at a time. On the landing they open in a dialog over the page
 * (a sheet as tall as the screen on a phone); on /waitlist they sit in the page.
 */
import { useEffect, useId, useRef, type FormEvent } from 'react'
import { useI18n } from '../i18n'
import { Icon } from '../Icon'
import { Announced } from './Announced'
import { FORM, STEP_COUNT, stepTitle, toggleMulti, visibleFields, type Answer, type FormField, type FormOption } from './form'
import { useWaitlist } from './useWaitlist'

export default function Questions({ inline = false }: { inline?: boolean }) {
  if (inline) {
    return (
      <div className="wl-card">
        <Steps />
      </div>
    )
  }
  return <QuestionsDialog />
}

/**
 * The page's own dialog, on the browser's <dialog>: opened as a modal it keeps the focus inside,
 * closes on Esc and puts the focus back where it was. Everything seen is drawn by the page.
 */
function QuestionsDialog() {
  const { t } = useI18n()
  const w = useWaitlist()
  const dialog = useRef<HTMLDialogElement>(null)
  const title = useId()
  useEffect(() => {
    const el = dialog.current
    if (!el) return
    if (!el.open) el.showModal()
    /* start at the question, not at the close button */
    el.querySelector<HTMLElement>('h3[tabindex]')?.focus()
    return () => el.close()
  }, [])
  return (
    <dialog
      ref={dialog}
      className="sheet"
      aria-labelledby={title}
      onClose={w.closeQuestions}
      onClick={(event) => {
        /* a click on the dimmed page around the sheet */
        if (event.target === dialog.current) dialog.current.close()
      }}
    >
      <div className="sheet__box">
        <header className="sheet__head">
          <p id={title}>{t.waitlist.questionsTitle}</p>
          <button type="button" className="icon-button" aria-label={t.waitlist.close} title={t.waitlist.close} onClick={() => dialog.current?.close()}>
            <Icon name="close" />
          </button>
        </header>
        <div className="sheet__body custom-scrollbar">
          <Steps />
        </div>
      </div>
    </dialog>
  )
}

function Steps() {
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
    <form className="wl-steps" noValidate onSubmit={submit}>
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
        {words.stepTitles[w.step] ?? stepTitle(w.step)}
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
        <button type="button" className="button button--ghost" disabled={w.busy} onClick={() => w.sendStep(true)}>
          {words.skip}
        </button>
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
              <Icon name="check" />
            </span>
            <span>{copy.label}</span>
          </label>
          {field.name === FORM.consent?.termsField && (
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
  const { t } = useI18n()
  const w = useWaitlist()
  const id = useId()
  const multi = p.field.type === 'multi'
  const picked = multi && Array.isArray(p.value) ? p.value : []
  const full = multi && p.field.max !== undefined && picked.length >= p.field.max
  return (
    <div className="wl-field" role="group" aria-labelledby={id}>
      <p id={id} className="wl-label">
        {p.label}
      </p>
      {/* at the cap the hint takes the help's place, by the question, and a reader hears it */}
      {(p.help || p.field.max !== undefined) && (
        <p className="wl-help" aria-live="polite">
          {full ? t.waitlist.capReached(p.field.max!) : p.help}
        </p>
      )}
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
