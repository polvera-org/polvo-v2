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
