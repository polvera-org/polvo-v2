import {
  ArrowUpIcon,
  CheckIcon,
  EqualsIcon,
  FileTextIcon,
  FolderIcon,
  FolderOpenIcon,
  LockSimpleIcon,
  PaperclipIcon,
  PlusIcon,
  TreeStructureIcon,
} from '@phosphor-icons/react'
import { useState, type CSSProperties, type ReactNode } from 'react'
import type { AgentId } from '../cast'
import { Face, LiveFace } from '../Face'
import { useI18n } from '../i18n'
import { Waitlist } from '../waitlist/Waitlist'
import { LanguageSwitch, Logo } from './Nav'
import { Reveal, SectionHead } from './parts'

const nth = (i: number) => ({ '--i': i }) as CSSProperties

/* ------------------------------------------------------------------ */
/* How it works: three beats, each with a small drawing                */
/* ------------------------------------------------------------------ */

const PLANNERS: AgentId[] = ['mila', 'pena', 'vero']

export function How() {
  const { t } = useI18n()
  const words = t.how
  const drawings: ReactNode[] = [
    <div className="mini-ask" key="ask">
      <p>{words.askSample}</p>
      <div>
        <PaperclipIcon />
        <span>
          <ArrowUpIcon weight="bold" />
        </span>
      </div>
    </div>,
    <div className="mini-plan" key="plan">
      <Face agent="polvo" size={44} />
      <svg viewBox="0 0 300 56" preserveAspectRatio="none" aria-hidden="true">
        <path d="M150 0 C150 34 50 20 50 56" pathLength="1" />
        <path d="M150 0 L150 56" pathLength="1" />
        <path d="M150 0 C150 34 250 20 250 56" pathLength="1" />
      </svg>
      <div className="mini-plan__row">
        {PLANNERS.map((agent, i) => (
          <div key={agent} style={nth(i)}>
            <Face agent={agent} size={32} />
            <span>{words.planSample[i]}</span>
          </div>
        ))}
      </div>
    </div>,
    <div className="mini-files" key="files">
      <p>
        <FolderOpenIcon />
        <b>{words.filesFolder}</b>
      </p>
      {words.filesSample.map((name, i) => (
        <p key={name} className="mini-files__file" style={nth(i)}>
          <FileTextIcon />
          {name}
          <CheckIcon weight="bold" />
        </p>
      ))}
    </div>,
  ]
  return (
    <section className="section" id="how" aria-labelledby="how-title">
      <SectionHead id="how-title" eyebrow={words.eyebrow} title={words.title} />
      <ol className="how">
        {words.steps.map((step, i) => (
          <li key={step.title}>
            <Reveal className="how__step" delay={i * 120}>
              <div className="how__art" aria-hidden="true">
                {drawings[i]}
              </div>
              <p className="how__n">0{i + 1}</p>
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
      <div className="split">
        <div>
          <SectionHead id="folders-title" eyebrow={words.eyebrow} title={words.title} lede={words.lede} />
          <Reveal>
            <ul className="points">
              {words.points.map((point) => (
                <li key={point.title}>
                  <b>{point.title}</b>
                  <span>{point.text}</span>
                </li>
              ))}
            </ul>
          </Reveal>
        </div>
        <Reveal className="twin" delay={120}>
          <div aria-hidden="true" className="twin__art">
            <div className="twin__pane">
              <p className="twin__label">{words.inPolvo}</p>
              <div className="twin__card">
                <p className="twin__head">
                  <FolderOpenIcon />
                  <b>{scenario.folder}</b>
                </p>
                {files.map((name, i) => (
                  <p key={name} className="twin__file" style={nth(i)}>
                    <FileTextIcon />
                    <span>{name}</span>
                    <i>{t.app.fresh}</i>
                  </p>
                ))}
              </div>
            </div>
            <span className="twin__equals">
              <EqualsIcon weight="bold" />
            </span>
            <div className="twin__pane">
              <p className="twin__label">{words.onDisk}</p>
              <div className="twin__card twin__card--disk">
                <p className="twin__dots">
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
                    <FileTextIcon />
                    <span>{name}</span>
                    <em>{words.justNow}</em>
                  </p>
                ))}
              </div>
            </div>
          </div>
          <p className="twin__same">{words.same}</p>
        </Reveal>
      </div>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* Safety: what is inside the sandbox and what stays outside           */
/* ------------------------------------------------------------------ */

export function Safety() {
  const { t } = useI18n()
  const words = t.safety
  const d = words.diagram
  return (
    <section className="section" id="safety" aria-labelledby="safety-title">
      <SectionHead id="safety-title" eyebrow={words.eyebrow} title={words.title} lede={words.lede} />
      <div className="safety">
        <Reveal className="fence">
          <p className="sr-only">{d.alt}</p>
          <div aria-hidden="true" className="fence__art">
            <p className="fence__label">{d.computer}</p>
            <div className="fence__outside">
              {d.outside.map((name, i) => (
                <span key={name} style={nth(i)}>
                  <FolderIcon />
                  {name}
                  <LockSimpleIcon weight="fill" />
                </span>
              ))}
            </div>
            <div className="fence__box">
              <p className="fence__label fence__label--box">{d.sandbox}</p>
              <div className="fence__team">
                <Face agent="polvo" size={52} emotion="working" />
                <Face agent="mila" size={40} />
                <Face agent="ayan" size={40} />
              </div>
              <div className="fence__inside">
                {d.attached.map((name) => (
                  <span key={name}>
                    <FolderOpenIcon />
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
          <p className="plain">{words.plain}</p>
        </Reveal>
      </div>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* The rest of the workspace, as six small cards                       */
/* ------------------------------------------------------------------ */

const MODELS = ['ChatGPT', 'Claude Code', 'Anthropic', 'OpenRouter', 'OpenCode Go', 'SubQ', 'Antigravity']

/* the wiki drawing: notes as dots, links as lines (x, y in a 240 x 132 box) */
const NOTES: [number, number][] = [
  [120, 66],
  [62, 34],
  [186, 30],
  [44, 96],
  [200, 100],
  [124, 116],
  [18, 54],
  [226, 62],
]
const LINKS: [number, number][] = [
  [0, 1],
  [0, 2],
  [0, 3],
  [0, 4],
  [0, 5],
  [1, 6],
  [2, 7],
  [3, 5],
  [4, 7],
]

export function More() {
  const { t } = useI18n()
  const words = t.more
  const plan = t.scenarios[0].tasks
  const cards: { key: keyof typeof words.cards; wide?: boolean; art: ReactNode }[] = [
    {
      key: 'panes',
      wide: true,
      art: (
        <div className="art-panes">
          {words.paneLabels.map((label, i) => (
            <div key={label} style={nth(i)}>
              <p>{label}</p>
              <i />
              <i />
              <i />
            </div>
          ))}
        </div>
      ),
    },
    {
      key: 'wiki',
      art: (
        <svg className="art-wiki" viewBox="0 0 240 132">
          {LINKS.map(([a, b], i) => (
            <line key={i} x1={NOTES[a][0]} y1={NOTES[a][1]} x2={NOTES[b][0]} y2={NOTES[b][1]} pathLength="1" style={nth(i)} />
          ))}
          {NOTES.map(([x, y], i) => (
            <circle key={i} cx={x} cy={y} r={i === 0 ? 9 : 5.5} data-hub={i === 0 || undefined} style={nth(i)} />
          ))}
        </svg>
      ),
    },
    {
      key: 'plans',
      art: (
        <div className="art-plan">
          {plan.map((task, i) => (
            <p key={task.agent} style={nth(i)}>
              <span className="status" data-state={i < 2 ? 'done' : 'working'}>
                {i < 2 && <CheckIcon weight="bold" />}
              </span>
              <span>{task.title}</span>
              <Face agent={task.agent} size={20} />
            </p>
          ))}
        </div>
      ),
    },
    {
      key: 'models',
      wide: true,
      art: (
        <div className="art-models">
          {MODELS.map((name, i) => (
            <span key={name} style={nth(i)}>
              {name}
            </span>
          ))}
        </div>
      ),
    },
    {
      key: 'skills',
      wide: true,
      art: (
        <div className="art-skill">
          <p>
            <TreeStructureIcon />
            skills/{t.team.skillsOf.pena[0]}/SKILL.md
          </p>
          {words.skillFile.map((line) => (
            <span key={line}>{line}</span>
          ))}
        </div>
      ),
    },
    {
      key: 'phone',
      art: (
        <div className="art-phone">
          <div>
            <p className="art-phone__you">{t.how.askSample}</p>
            <p className="art-phone__agent">
              <Face agent="polvo" size={18} />
              <i />
            </p>
            <p className="art-phone__agent">
              <i />
            </p>
          </div>
        </div>
      ),
    },
  ]
  return (
    <section className="section" id="workspace" aria-labelledby="more-title">
      <SectionHead id="more-title" eyebrow={words.eyebrow} title={words.title} />
      <div className="bento">
        {cards.map((card, i) => (
          <Reveal key={card.key} className={card.wide ? 'bento__card bento__card--wide' : 'bento__card'} delay={(i % 3) * 90}>
            <div className="bento__art" aria-hidden="true">
              {card.art}
            </div>
            <h3>{words.cards[card.key].title}</h3>
            <p>{words.cards[card.key].text}</p>
          </Reveal>
        ))}
      </div>
    </section>
  )
}

/* ------------------------------------------------------------------ */
/* Questions                                                           */
/* ------------------------------------------------------------------ */

export function Faq() {
  const { t } = useI18n()
  const [open, setOpen] = useState<ReadonlySet<number>>(new Set([0]))
  function toggle(index: number) {
    const next = new Set(open)
    if (!next.delete(index)) next.add(index)
    setOpen(next)
  }
  return (
    <section className="section section--narrow" id="faq" aria-labelledby="faq-title">
      <SectionHead id="faq-title" eyebrow={t.faq.eyebrow} title={t.faq.title} />
      <Reveal className="faq">
        {t.faq.items.map((item, i) => (
          <div className="faq__item" key={item.q} data-open={open.has(i) || undefined}>
            <h3>
              <button type="button" aria-expanded={open.has(i)} aria-controls={`faq-${i}`} id={`faq-q-${i}`} onClick={() => toggle(i)}>
                {item.q}
                <PlusIcon aria-hidden="true" />
              </button>
            </h3>
            <div className="faq__answer" id={`faq-${i}`} role="region" aria-labelledby={`faq-q-${i}`} inert={!open.has(i)}>
              <p>{item.a}</p>
            </div>
          </div>
        ))}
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
        <LiveFace agent="polvo" size={112} emotion="happy" />
        <h2 id="final-title">{t.final.title}</h2>
        <p className="lede">{t.final.lede}</p>
        <div className="final__form">
          <Waitlist placement="final" />
        </div>
      </Reveal>
    </section>
  )
}

export function Footer() {
  const { t } = useI18n()
  return (
    <footer className="footer">
      <div className="footer__inner">
        <div>
          <a className="logo" href="/" aria-label={t.nav.home}>
            <Logo />
          </a>
          <p>{t.footer.line}</p>
        </div>
        <nav aria-label="Legal">
          <a href="/terms">{t.footer.terms}</a>
          <a href="/privacy">{t.footer.privacy}</a>
          <a href="mailto:hello@polvo.work">{t.footer.contact}</a>
          <LanguageSwitch />
        </nav>
      </div>
      <p className="footer__rights">{t.footer.rights}</p>
    </footer>
  )
}

