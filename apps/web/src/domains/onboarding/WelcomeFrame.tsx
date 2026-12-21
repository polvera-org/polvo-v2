import type { ReactNode } from "react";
import "../../app/brand.css";
import "./onboarding.css";

/** The page of the sign-in screen and of each first-run step: the octopus, a short question, one line of help, the form. */
export function WelcomeFrame({
  title,
  lead,
  children,
}: {
  title: string;
  lead?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <main className="welcome brand-backdrop">
      <div className="welcome-column">
        <header>
          <img className="brand-mark" src="/polvo.svg" alt="" />
          <h1>{title}</h1>
          {lead && <p>{lead}</p>}
        </header>
        {children}
      </div>
    </main>
  );
}
