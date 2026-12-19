export function BackendUnavailable() {
  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">POLVO</div>
          <h1>Start the Polvo server</h1>
          <p>
            This page needs the local Polvo service. Run{' '}
            <code>cargo run -p polvo -- serve --runtime live --port 4141</code>, then reload.
          </p>
        </div>
      </header>
    </main>
  )
}
