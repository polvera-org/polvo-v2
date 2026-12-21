import type { ReactNode } from 'react'

/** The four empty-page illustrations: one family, drawn in the colours of the agents' avatars. */
function Art({ children }: { children: ReactNode }) {
  return (
    <svg className="empty-art" viewBox="0 0 240 160" aria-hidden="true">
      <path className="ea-ground" d="M28 142h184" />
      {children}
    </svg>
  )
}

/** Agents: a small team, one of them with something to say. */
export function AgentsArt() {
  return (
    <Art>
      <rect className="ea-lilac" x="30" y="84" width="56" height="58" rx="18" />
      <rect className="ea-lilac" x="82" y="102" width="8" height="14" rx="4" />
      <circle className="ea-ink" cx="49" cy="108" r="3.6" />
      <circle className="ea-ink" cx="68" cy="108" r="3.6" />
      <path className="ea-lagoon" d="M82 96a38 38 0 0 1 76 0v32c0 8-5 14-11 14s-9-6-13-10c-4 4-7 10-14 10s-10-6-14-10c-4 4-8 10-12 10s-12-6-12-14Z" />
      <circle className="ea-ink" cx="105" cy="98" r="4" />
      <circle className="ea-ink" cx="132" cy="98" r="4" />
      <path className="ea-ink-line" d="M113 110q5 4 10 0" />
      <path className="ea-apricot" d="M170 112l2-24 15 11ZM206 112l-2-24-15 11Z" />
      <path className="ea-apricot" d="M168 142v-26a20 20 0 0 1 40 0v26Z" />
      <circle className="ea-ink" cx="180" cy="116" r="3.4" />
      <circle className="ea-ink" cx="197" cy="116" r="3.4" />
      <rect className="ea-paper" x="138" y="24" width="60" height="30" rx="15" />
      <path className="ea-paper" d="M146 52l-4 10 14-8Z" />
      <circle className="ea-dot ea-dot-1" cx="156" cy="39" r="3.2" />
      <circle className="ea-dot ea-dot-2" cx="168" cy="39" r="3.2" />
      <circle className="ea-dot ea-dot-3" cx="180" cy="39" r="3.2" />
    </Art>
  )
}

/** Skills: a recipe card, its steps ticked off. */
export function SkillsArt() {
  return (
    <Art>
      <rect className="ea-moss" x="64" y="22" width="104" height="120" rx="12" transform="rotate(6 116 142)" />
      <rect className="ea-paper" x="64" y="22" width="104" height="120" rx="12" />
      <rect className="ea-lagoon" x="78" y="36" width="42" height="7" rx="3.5" />
      <g>
        <circle className="ea-moss" cx="85" cy="68" r="7" />
        <path className="ea-ink-line" d="M81.5 68l2.6 2.6 4.6-5" />
        <rect className="ea-rule" x="99" y="65" width="52" height="6" rx="3" />
        <circle className="ea-moss" cx="85" cy="92" r="7" />
        <path className="ea-ink-line" d="M81.5 92l2.6 2.6 4.6-5" />
        <rect className="ea-rule" x="99" y="89" width="40" height="6" rx="3" />
        <circle className="ea-ring" cx="85" cy="116" r="7" />
        <rect className="ea-rule" x="99" y="113" width="46" height="6" rx="3" />
      </g>
      <path className="ea-apricot" d="M180 38c1.6 9 4.6 12 14 14-9.4 2-12.4 5-14 14-1.6-9-4.6-12-14-14 9.4-2 12.4-5 14-14Z" />
      <path className="ea-lilac" d="M52 98c1 5 2.6 6.6 8 8-5.4 1.4-7 3-8 8-1-5-2.6-6.6-8-8 5.4-1.4 7-3 8-8Z" />
    </Art>
  )
}

/** Projects: folders of real work, papers sticking out. */
export function ProjectsArt() {
  return (
    <Art>
      <g transform="translate(14 0)">
      <path className="ea-sage" d="M36 142V58a8 8 0 0 1 8-8h40l10 12h72a8 8 0 0 1 8 8v72Z" />
      <rect className="ea-paper" x="62" y="38" width="58" height="62" rx="6" transform="rotate(-5 91 69)" />
      <rect className="ea-paper" x="106" y="34" width="58" height="62" rx="6" transform="rotate(4 135 65)" />
      <rect className="ea-rule" x="74" y="52" width="30" height="5" rx="2.5" transform="rotate(-5 89 54)" />
      <rect className="ea-rule" x="119" y="48" width="32" height="5" rx="2.5" transform="rotate(4 135 50)" />
      <path className="ea-oat" d="M60 142V84a8 8 0 0 1 8-8h36l9 11h55a8 8 0 0 1 8 8v47Z" />
      <circle className="ea-ink" cx="108" cy="112" r="3.6" />
      <circle className="ea-ink" cx="132" cy="112" r="3.6" />
      <path className="ea-ink-line" d="M114 122q6 5 12 0" />
      </g>
    </Art>
  )
}

/** Wiki: notes, linked. */
export function WikiArt() {
  return (
    <Art>
      <path className="ea-link" d="M120 90L58 50M120 90L188 46M120 90L62 124M120 90L188 120" />
      <rect className="ea-paper" x="38" y="34" width="40" height="30" rx="7" />
      <rect className="ea-rule" x="46" y="43" width="24" height="5" rx="2.5" />
      <rect className="ea-rule" x="46" y="52" width="16" height="5" rx="2.5" />
      <rect className="ea-paper" x="168" y="30" width="40" height="30" rx="7" />
      <rect className="ea-rule" x="176" y="39" width="24" height="5" rx="2.5" />
      <rect className="ea-rule" x="176" y="48" width="16" height="5" rx="2.5" />
      <rect className="ea-paper" x="42" y="110" width="40" height="30" rx="7" />
      <rect className="ea-rule" x="50" y="119" width="24" height="5" rx="2.5" />
      <rect className="ea-rule" x="50" y="128" width="16" height="5" rx="2.5" />
      <rect className="ea-paper" x="168" y="104" width="40" height="30" rx="7" />
      <rect className="ea-rule" x="176" y="113" width="24" height="5" rx="2.5" />
      <rect className="ea-rule" x="176" y="122" width="16" height="5" rx="2.5" />
      <rect className="ea-lagoon" x="90" y="68" width="60" height="44" rx="10" />
      <rect className="ea-ink-rule" x="102" y="81" width="36" height="6" rx="3" />
      <rect className="ea-ink-rule" x="102" y="93" width="24" height="6" rx="3" />
    </Art>
  )
}
