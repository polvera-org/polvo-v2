import { useEffect, useState, type CSSProperties, type ReactNode } from 'react'
import { Face, LiveFace } from '../Face'
import { useI18n } from '../i18n'
import { Icon } from '../Icon'
import { VERSION } from '../version'
import { Waitlist } from '../waitlist/Waitlist'
import { Logo } from './Nav'
import { Reveal, SectionHead } from './parts'

const nth = (i: number) => ({ '--i': i }) as CSSProperties

/** What it takes to use Polvo today, said next to each form so nobody signs up for something they cannot run. */
export function Requirements() {
  const { t } = useI18n()
  return <p className="requirements">{t.hero.requirements}</p>
}

/* ------------------------------------------------------------------ */
/* How it works: three short captions under the scene that shows it    */
/* ------------------------------------------------------------------ */

export function How() {
  const { t } = useI18n()
  return (
    <section className="how" id="how" aria-labelledby="how-title">
      <h2 id="how-title">{t.how.title}</h2>
      <ol>
        {t.how.steps.map((step, i) => (
          <li key={step.title}>
            <Reveal delay={i * 90}>
              <span className="how__n" aria-hidden="true">
                {i + 1}
              </span>
              <h3>{step.title}</h3>
              <p>{step.text}</p>
            </Reveal>
          </li>
        ))}
      </ol>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* Real folders: the same files in Polvo and on the disk               */
/* ------------------------------------------------------------------ */

export function Folders() {
  const { t } = useI18n()
  const words = t.folders
  const scenario = t.scenarios[0]
  const files = scenario.tasks.map((task) => task.file)
  return (
    <section className="section" id="folders" aria-labelledby="folders-title">
      <SectionHead id="folders-title" eyebrow={words.eyebrow} title={words.title} lede={words.lede} />
      <Reveal className="twin">
        <div aria-hidden="true" className="twin__art">
          <div className="twin__pane">
            <p className="twin__label">{words.inPolvo}</p>
            <div className="twin__card">
              <p className="twin__bar">
                <b>{t.app.files}</b>
              </p>
              <p className="twin__folder">
                <Icon name="caretDown" />
                <Icon name="folderOpen" />
                <b>{scenario.folder}</b>
              </p>
              {files.map((name, i) => (
                <p key={name} className="twin__file twin__file--tree" style={nth(i)}>
                  <Icon name="file" />
                  <span>{name}</span>
                </p>
              ))}
            </div>
          </div>
          <span className="twin__equals">
            <Icon name="equals" />
          </span>
          <div className="twin__pane">
            <p className="twin__label">{words.onDisk}</p>
            <div className="twin__card">
              <p className="twin__bar twin__bar--disk">
                <i />
                <i />
                <i />
                <span>~/{scenario.folder}</span>
              </p>
              <p className="twin__cols">
                <span>{words.columns.name}</span>
                <span>{words.columns.modified}</span>
              </p>
              {files.map((name, i) => (
                <p key={name} className="twin__file" style={nth(i)}>
                  <Icon name="file" />
                  <span>{name}</span>
                  <em>{words.justNow}</em>
                </p>
              ))}
            </div>
          </div>
        </div>
        <p className="twin__same">{words.same}</p>
      </Reveal>
      <Reveal>
        <ul className="points points--row">
          {words.points.map((point) => (
            <li key={point.title}>
              <b>{point.title}</b>
              <span>{point.text}</span>
            </li>
          ))}
        </ul>
      </Reveal>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* Safety: a dark band, with what is inside the sandbox and what is not */
/* ------------------------------------------------------------------ */

export function Safety() {
  const { t } = useI18n()
  const words = t.safety
  const d = words.diagram
  return (
    <section className="band" id="safety" aria-labelledby="safety-title">
      <div className="band__inner">
        <Reveal className="band__head">
          <p className="eyebrow">{words.eyebrow}</p>
          <h2 id="safety-title">{words.title}</h2>
          <p className="lede">{words.lede}</p>
        </Reveal>
        <div className="safety">
          <Reveal className="fence">
            <p className="sr-only">{d.alt}</p>
            <div aria-hidden="true" className="fence__art">
              <p className="fence__label">{d.computer}</p>
              <div className="fence__outside">
                {d.outside.map((name) => (
                  <span key={name}>
                    <Icon name="folder" />
                    {name}
                    <Icon name="lock" />
                  </span>
                ))}
              </div>
              <div className="fence__box">
                <p className="fence__label fence__label--box">{d.sandbox}</p>
                <div className="fence__team">
                  <Face agent="mila" size={40} />
                  <Face agent="polvo" size={56} emotion="working" />
                  <Face agent="ayan" size={40} />
                </div>
                <div className="fence__inside">
                  {d.attached.map((name) => (
                    <span key={name}>
                      <Icon name="folderOpen" />
                      {name}
                    </span>
                  ))}
                </div>
              </div>
            </div>
          </Reveal>
          <Reveal delay={120}>
            <ul className="points points--grid">
              {words.points.map((point) => (
                <li key={point.title}>
                  <b>{point.title}</b>
                  <span>{point.text}</span>
                </li>
              ))}
            </ul>
          </Reveal>
        </div>
        <Reveal className="plain">
          <p className="plain__label">{words.plainLabel}</p>
          <p className="plain__text">{words.plain}</p>
        </Reveal>
      </div>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* One call to join in the middle of the page                          */
/* ------------------------------------------------------------------ */

export function Invite({ onJoin }: { onJoin: () => void }) {
  const { t } = useI18n()
  return (
    <section className="invite" aria-labelledby="invite-title">
      <Reveal className="invite__inner">
        <div>
          <h2 id="invite-title">{t.invite.title}</h2>
          <p>{t.invite.text(VERSION)}</p>
        </div>
        <a
          className="button button--primary"
          href="#join"
          onClick={(event) => {
            event.preventDefault()
            onJoin()
          }}
        >
          {t.nav.join}
          <Icon name="arrowRight" />
        </a>
      </Reveal>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* The rest of the workspace: three small pieces of the app            */
/* ------------------------------------------------------------------ */

const SIGN_INS = ['ChatGPT', 'Claude Code']
const KEYS = ['OpenAI', 'OpenRouter']

/** A note's text, with its [[links]] drawn as the app draws them. */
function linked(text: string): ReactNode[] {
  return text.split(/(\[\[[^\]]+\]\])/).map((part, i) => (part.startsWith('[[') ? <span key={i}>{part.slice(2, -2)}</span> : part))
}

export function More() {
  const { t } = useI18n()
  const words = t.more
  const cards: { key: keyof typeof words.cards; art: ReactNode }[] = [
    {
      key: 'wiki',
      art: (
        <div className="piece">
          <p className="piece__path">
            <Icon name="file" />
            {words.note.path}
          </p>
          <p className="piece__title">{words.note.title}</p>
          <p className="piece__note">{linked(words.note.text)}</p>
        </div>
      ),
    },
    {
      key: 'skills',
      art: (
        <div className="piece">
          <p className="piece__path">
            <Icon name="file" />
            skills/{t.team.skillsOf.pena[0]}/SKILL.md
          </p>
          <p className="piece__code">
            {words.skillFile.map((line, i) => (
              <span key={line} data-heading={i === 0 || undefined}>
                {line}
              </span>
            ))}
          </p>
        </div>
      ),
    },
    {
      key: 'models',
      art: (
        <div className="piece piece--list">
          {[...SIGN_INS.map((name) => [name, 'user', words.signIn] as const), ...KEYS.map((name) => [name, 'key', words.apiKey] as const)].map(([name, icon, kind]) => (
            <p key={name}>
              <Icon name={icon} />
              <b>{name}</b>
              <span>{kind}</span>
            </p>
          ))}
        </div>
      ),
    },
  ]
  return (
    <section className="section" id="workspace" aria-labelledby="more-title">
      <SectionHead id="more-title" eyebrow={words.eyebrow} title={words.title} />
      <div className="cards">
        {cards.map((card, i) => (
          <Reveal key={card.key} className="card" delay={i * 90}>
            <div className="card__art" aria-hidden="true">
              {card.art}
            </div>
            <h3>{words.cards[card.key].title}</h3>
            <p>{words.cards[card.key].text}</p>
          </Reveal>
        ))}
      </div>
      <Reveal>
        <p className="more__phone">{words.phone}</p>
      </Reveal>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* Questions                                                           */
/* ------------------------------------------------------------------ */

export function Faq() {
  const { t } = useI18n()
  const [open, setOpen] = useState<ReadonlySet<number>>(new Set())
  /* Without scripts every answer is open to read (the styles fold them only under `html.js`),
     so nothing is marked as closed until the script is here to open it. */
  const [live, setLive] = useState(false)
  useEffect(() => setLive(true), [])
  function toggle(index: number) {
    const next = new Set(open)
    if (!next.delete(index)) next.add(index)
    setOpen(next)
  }
  return (
    <section className="section section--narrow" id="faq" aria-labelledby="faq-title">
      <SectionHead id="faq-title" eyebrow={t.faq.eyebrow} title={t.faq.title} />
      <Reveal className="faq">
        {t.faq.items.map((item, i) => {
          const shown = open.has(i)
          return (
            <div className="faq__item" key={item.q} data-open={shown || undefined}>
              <h3>
                <button type="button" aria-expanded={shown || !live} aria-controls={`faq-${i}`} id={`faq-q-${i}`} onClick={() => toggle(i)}>
                  {item.q}
                  <Icon name="plus" />
                </button>
              </h3>
              <div className="faq__answer" id={`faq-${i}`} role="region" aria-labelledby={`faq-q-${i}`} inert={live && !shown}>
                <p>{item.a}</p>
              </div>
            </div>
          )
        })}
      </Reveal>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* The last call to join, and the footer                               */
/* ------------------------------------------------------------------ */

export function Final() {
  const { t } = useI18n()
  return (
    <section className="final" id="join" aria-labelledby="final-title">
      <Reveal className="final__inner">
        <LiveFace agent="polvo" size={84} emotion="happy" />
        <h2 id="final-title">{t.final.title}</h2>
        <p className="lede">{t.final.lede}</p>
        <div className="final__form">
          <Waitlist placement="final" />
          <Requirements />
        </div>
      </Reveal>
    </section>
  )
}

export function Footer() {
  const { t, href } = useI18n()
  return (
    <footer className="footer">
      <div className="footer__inner">
        <div>
          <a className="logo" href={href('home')} aria-label={t.nav.home}>
            <Logo />
          </a>
          <p>{t.footer.line}</p>
        </div>
        <nav aria-label="Legal">
          <a href="/terms">{t.footer.terms}</a>
          <a href="/privacy">{t.footer.privacy}</a>
          <a href="mailto:hello@polvo.work">{t.footer.contact}</a>
        </nav>
      </div>
      <p className="footer__rights">{t.footer.rights}</p>
    </footer>
  )
}
