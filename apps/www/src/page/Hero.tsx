import { useCallback, useEffect, useRef, useState } from 'react'
import { useInView, usePageVisible, useReducedMotion } from '../hooks'
import { useI18n } from '../i18n'
import { Icon } from '../Icon'
import { ProductScene } from '../scene/ProductScene'
import { LAST_BEAT } from '../scene/useSceneStep'
import { Waitlist } from '../waitlist/Waitlist'
import { Requirements } from './sections'

export function Hero() {
  const { t, locale } = useI18n()
  const frame = useRef<HTMLElement>(null)
  /* the scene waits until most of it is on screen, so nobody arrives to a finished one; once
     begun it plays on while a good part of it can still be seen */
  const mostly = useInView(frame, { threshold: 0.6 })
  const partly = useInView(frame, { threshold: 0.25 })
  const visible = usePageVisible()
  const reduced = useReducedMotion()
  /* The built page shows the finished scene, which is what a visitor without scripts keeps. Once
     the script is here the scene starts from the beginning, unless less motion was asked for. */
  const [live, setLive] = useState(false)
  useEffect(() => setLive(true), [])
  const [job, setJob] = useState(0)
  const [run, setRun] = useState(0)
  const [ended, setEnded] = useState(false)
  const [begun, setBegun] = useState(false)
  useEffect(() => {
    if (mostly) setBegun(true)
  }, [mostly])
  const scenario = t.scenarios[job]
  const moving = live && !reduced
  const play = (index: number) => {
    setJob(index)
    setRun(run + 1)
    setEnded(false)
    setBegun(true)
    frame.current?.scrollIntoView({ block: 'nearest' })
  }
  const onEnd = useCallback(() => setEnded(true), [])
  /* when a job has played, the next one is offered with a quiet pulse */
  const next = ended ? (job + 1) % t.scenarios.length : -1
  return (
    <section className="hero" aria-labelledby="hero-title">
      <div className="hero__copy">
        <p className="hero__eyebrow">{t.hero.eyebrow}</p>
        <h1 id="hero-title">
          {t.hero.title.map((line) => (
            <span key={line}>{line} </span>
          ))}
        </h1>
        <p className="lede hero__lede">{t.hero.lede}</p>
        <div className="hero__form">
          <Waitlist placement="hero" />
          <Requirements />
        </div>
      </div>
      <div className="hero__stage">
        <div className="hero__glow" aria-hidden="true" />
        <div className="jobs" role="group" aria-label={t.hero.jobs}>
          <p className="jobs__label" aria-hidden="true">
            {t.hero.jobs}
          </p>
          <div className="jobs__row">
            {t.scenarios.map((s, i) => (
              <button key={s.id} type="button" className="jobs__chip" aria-pressed={i === job} data-next={i === next || undefined} onClick={() => play(i)}>
                {s.label}
              </button>
            ))}
          </div>
        </div>
        <figure className="window" ref={frame} data-live={live || undefined}>
          <p className="sr-only">{t.app.alt(scenario)}</p>
          <div aria-hidden="true">
            <ProductScene
              key={`${moving}-${locale}-${job}-${run}`}
              scenario={scenario}
              words={t.app}
              first={moving ? 0 : LAST_BEAT}
              playing={begun && partly && visible}
              onEnd={onEnd}
            />
          </div>
        </figure>
        <p className="hero__caption">
          {t.hero.sceneCaption}
          {moving && (
            <button type="button" className="text-button" onClick={() => play(job)}>
              <Icon name="replay" />
              {t.hero.replay}
            </button>
          )}
        </p>
      </div>
    </section>
  )
}
