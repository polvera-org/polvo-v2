import type { ReactNode } from 'react'

/** A drawing for an empty page, in the colours of the agents' avatars. */
function Art({ children }: { children: ReactNode }) {
  return (
    <svg className="empty-art" viewBox="0 0 240 160" aria-hidden="true">
      <path className="ea-ground" d="M28 142h184" />
      {children}
    </svg>
  )
}

/** Tasks: a list, the first one in work. */
export function TasksArt() {
  return (
    <Art>
      <rect className="ea-lagoon" x="52" y="30" width="136" height="32" rx="10" />
      <circle className="ea-check" cx="70" cy="46" r="7" />
      <rect className="ea-ink-rule" x="86" y="43" width="72" height="6" rx="3" />
      <rect className="ea-paper" x="52" y="70" width="136" height="28" rx="9" />
      <circle className="ea-link" cx="70" cy="84" r="6" />
      <rect className="ea-rule" x="86" y="81.5" width="56" height="5" rx="2.5" />
      <rect className="ea-paper" x="52" y="106" width="136" height="28" rx="9" />
      <circle className="ea-link" cx="70" cy="120" r="6" />
      <rect className="ea-rule" x="86" y="117.5" width="40" height="5" rx="2.5" />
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

/** Logs: what happened in a turn, one thing after the other. */
export function LogsArt() {
  return (
    <Art>
      <path className="ea-link" d="M66 42v84" />
      <circle className="ea-lagoon" cx="66" cy="40" r="13" />
      <rect className="ea-paper" x="92" y="26" width="104" height="28" rx="9" />
      <rect className="ea-ink-rule" x="104" y="37" width="62" height="6" rx="3" />
      <circle className="ea-paper" cx="66" cy="84" r="9" />
      <rect className="ea-paper" x="92" y="70" width="84" height="28" rx="9" />
      <rect className="ea-rule" x="104" y="81.5" width="46" height="5" rx="2.5" />
      <circle className="ea-paper" cx="66" cy="126" r="9" />
      <rect className="ea-paper" x="92" y="112" width="96" height="24" rx="9" />
      <rect className="ea-rule" x="104" y="121.5" width="58" height="5" rx="2.5" />
    </Art>
  )
}
