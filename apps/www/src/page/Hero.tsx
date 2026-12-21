import { ArrowClockwiseIcon } from '@phosphor-icons/react'
import { useRef, useState } from 'react'
import { useInView, usePageVisible, useReducedMotion } from '../hooks'
import { useI18n } from '../i18n'
import { ProductScene } from '../scene/ProductScene'
import { Waitlist } from '../waitlist/Waitlist'

export function Hero() {
  const { t, locale } = useI18n()
  const stage = useRef<HTMLDivElement>(null)
  const seen = useInView(stage, { threshold: 0.2 })
  const visible = usePageVisible()
  const reduced = useReducedMotion()
  const [run, setRun] = useState(0)
  const scenario = t.scenarios[0]
  return (
    <section className="hero" aria-labelledby="hero-title">
      <div className="hero__copy">
        <p className="eyebrow hero__eyebrow">{t.hero.eyebrow}</p>
        <h1 id="hero-title">
          {t.hero.title.map((line) => (
            <span key={line}>{line} </span>
          ))}
        </h1>
        <p className="lede hero__lede">{t.hero.lede}</p>
        <div className="hero__form">
          <Waitlist placement="hero" />
        </div>
      </div>
      <div className="hero__stage" ref={stage}>
        <div className="hero__glow" aria-hidden="true" />
        <figure className="window">
          <p className="sr-only">{t.app.alt(scenario)}</p>
          <div aria-hidden="true">
            <ProductScene key={`${locale}-${run}`} scenario={scenario} words={t.app} roles={t.roles} playing={seen && visible} still={reduced} />
          </div>
        </figure>
        <p className="hero__caption">
          {t.hero.sceneCaption}
          {!reduced && (
            <button type="button" className="text-button" onClick={() => setRun(run + 1)}>
              <ArrowClockwiseIcon aria-hidden="true" />
              {t.hero.replay}
            </button>
          )}
        </p>
      </div>
    </section>
  )
}
