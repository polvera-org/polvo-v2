import type { ReactNode } from 'react'
import './onboarding.css'

/** The page of the sign-in screen and of each first-run step: a short question, one line of help, the form. */
export function WelcomeFrame({ title, lead, children }: { title: string; lead?: ReactNode; children: ReactNode }) {
  return (
    <main className="welcome">
      <div className="welcome-column">
        <header>
          <h1>{title}</h1>
          {lead && <p>{lead}</p>}
        </header>
        {children}
      </div>
    </main>
  )
}
