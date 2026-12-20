import { Button } from '../ui/Button'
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
      <div className="stack">
        <Button variant="primary" onClick={onConnect}>
          Open Credentials
        </Button>
        <Button variant="quiet" onClick={onSkip}>
          Continue without connecting
        </Button>
      </div>
    </main>
  )
}
