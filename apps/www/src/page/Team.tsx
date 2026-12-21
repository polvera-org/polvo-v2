import { FileTextIcon } from '@phosphor-icons/react'
import { useState } from 'react'
import { CAST, TEAM, type AgentId } from '../cast'
import { LiveFace } from '../Face'
import { useI18n } from '../i18n'
import { Reveal, SectionHead } from './parts'

/** The sample team: pick an agent and read the file that makes it who it is. */
export function Team() {
  const { t } = useI18n()
  const [picked, setPicked] = useState<AgentId>('polvo')
  const words = t.team
  function onKeyDown(event: React.KeyboardEvent) {
    const move = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
    if (!move) return
    event.preventDefault()
    const next = TEAM[(TEAM.indexOf(picked) + move + TEAM.length) % TEAM.length]
    setPicked(next)
    document.getElementById(`team-tab-${next}`)?.focus()
  }
  return (
    <section className="section" id="team" aria-labelledby="team-title">
      <SectionHead id="team-title" eyebrow={words.eyebrow} title={words.title} lede={words.lede} />
      <Reveal className="team">
        <div className="team__row" role="tablist" aria-label={words.pick} onKeyDown={onKeyDown}>
          {TEAM.map((agent) => (
            <button
              key={agent}
              id={`team-tab-${agent}`}
              type="button"
              role="tab"
              className="team__agent"
              aria-selected={picked === agent}
              aria-controls="team-panel"
              tabIndex={picked === agent ? 0 : -1}
              onClick={() => setPicked(agent)}
            >
              <span className="team__face">
                <LiveFace agent={agent} size={72} emotion={picked === agent ? 'happy' : null} />
              </span>
              <b>{CAST[agent].name}</b>
              <span>{t.roles[agent]}</span>
            </button>
          ))}
        </div>
        <div className="team__panel" id="team-panel" role="tabpanel" aria-labelledby={`team-tab-${picked}`}>
          <div className="doc" key={picked}>
            <p className="doc__path">
              <FileTextIcon aria-hidden="true" />
              agents/{picked}/SOUL.md
            </p>
            <p className="doc__title">
              {CAST[picked].name} <span>· {t.roles[picked]}</span>
            </p>
            <p className="doc__label">{words.personality}</p>
            <p className="doc__text">{words.souls[picked]}</p>
            <p className="doc__label">{words.skills}</p>
            <p className="doc__chips">
              {words.skillsOf[picked].map((skill) => (
                <span key={skill}>{skill}</span>
              ))}
            </p>
          </div>
        </div>
        <p className="team__note">{words.note}</p>
      </Reveal>
    </section>
  )
}
