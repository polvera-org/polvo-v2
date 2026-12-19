export function FirstUseProvider({
  onConnect,
  onSkip,
}: {
  onConnect: () => void
  onSkip: () => void
}) {
  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">FIRST USE</div>
          <h1>Connect a model account</h1>
          <p>Polvo needs one model account before the first live chat. You can add more later in Settings.</p>
        </div>
      </header>
      <div className="pref-stack">
        <button className="primary" type="button" onClick={onConnect}>
          Open Credentials
        </button>
        <button type="button" onClick={onSkip}>
          Continue without connecting
        </button>
      </div>
    </main>
  )
}
