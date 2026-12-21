import { useRef, useState } from 'react'
import { useInView, usePageVisible, useReducedMotion } from '../hooks'
import { useI18n } from '../i18n'
import { ProductScene } from '../scene/ProductScene'
import { Reveal, SectionHead } from './parts'

/** Pick a job and the scene replays with it. */
export function Cases() {
  const { t, locale } = useI18n()
  const stage = useRef<HTMLDivElement>(null)
  const seen = useInView(stage, { threshold: 0.25 })
  const visible = usePageVisible()
  const reduced = useReducedMotion()
  const [picked, setPicked] = useState(1)
  const [run, setRun] = useState(0)
  const scenario = t.scenarios[picked]
  function pick(index: number) {
    setPicked(index)
    setRun(run + 1)
  }
  function onKeyDown(event: React.KeyboardEvent) {
    const move = event.key === 'ArrowDown' || event.key === 'ArrowRight' ? 1 : event.key === 'ArrowUp' || event.key === 'ArrowLeft' ? -1 : 0
    if (!move) return
    event.preventDefault()
    const next = (picked + move + t.scenarios.length) % t.scenarios.length
    pick(next)
    document.getElementById(`case-tab-${next}`)?.focus()
  }
  return (
    <section className="section" id="cases" aria-labelledby="cases-title">
      <SectionHead id="cases-title" eyebrow={t.cases.eyebrow} title={t.cases.title} lede={t.cases.lede} />
      <Reveal className="cases">
        <div className="cases__tabs" role="tablist" aria-label={t.cases.pick} onKeyDown={onKeyDown}>
          {t.scenarios.map((s, index) => (
            <button
              key={s.id}
              id={`case-tab-${index}`}
              type="button"
              role="tab"
              className="cases__tab"
              aria-selected={picked === index}
              aria-controls="case-panel"
              tabIndex={picked === index ? 0 : -1}
              onClick={(event) => {
                pick(index)
                /* on a phone the jobs are one row that scrolls sideways */
                event.currentTarget.scrollIntoView({ block: 'nearest', inline: 'center' })
              }}
            >
              <b>{s.label}</b>
              <span>“{s.ask}”</span>
            </button>
          ))}
        </div>
        <div className="cases__stage window" id="case-panel" role="tabpanel" aria-labelledby={`case-tab-${picked}`} ref={stage}>
          <p className="sr-only">{t.app.alt(scenario)}</p>
          <div aria-hidden="true">
            <ProductScene key={`${locale}-${scenario.id}-${run}`} scenario={scenario} words={t.app} roles={t.roles} playing={seen && visible} still={reduced} compact />
          </div>
        </div>
      </Reveal>
    </section>
  )
}
