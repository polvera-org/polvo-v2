// Until Polvo raises its own events, the page must not promise a run. The clock that raises them takes this file away.

/** Above the schedules: what this version does, and does not do. */
export function NothingStartsYet() {
  return (
    <p className="extension-error schedule-note" role="note">
      <b>Nothing on this page starts by itself yet.</b> This version of Polvo keeps your schedules and the workflows
      you turn on, but does not run them. A later version will.
    </p>
  )
}

/** The same in short, on every card: the note above scrolls away. */
export const NotYet = () => <b>Does not run yet.</b>
