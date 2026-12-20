import { useEffect, useState } from 'react'
import { getWikiSearchSetup, installWikiSearch, type WikiSearchSetup } from '../../api'
import { Button } from '../../ui/Button'

const size = (bytes: number) =>
  bytes >= 1e9 ? `${(bytes / 1e9).toFixed(1)} GB` : `${Math.round(bytes / 1e6)} MB`

/** Install of qmd, which lets wiki search find notes by meaning. It serves every space. */
export function SpaceWikiSearch() {
  const [setup, setSetup] = useState<WikiSearchSetup>()
  const [error, setError] = useState<string>()

  useEffect(() => {
    void getWikiSearchSetup()
      .then(setSetup)
      .catch((err: unknown) => setError(err instanceof Error ? err.message : 'Could not load wiki search'))
  }, [])

  useEffect(() => {
    if (setup?.state !== 'installing') return
    const timer = window.setInterval(() => {
      void getWikiSearchSetup()
        .then(setSetup)
        .catch(() => undefined)
    }, 1000)
    return () => window.clearInterval(timer)
  }, [setup?.state])

  const install = () => {
    setError(undefined)
    void installWikiSearch()
      .then(setSetup)
      .catch((err: unknown) => setError(err instanceof Error ? err.message : 'Could not start the install'))
  }

  return (
    <section className="stack pref-group" data-testid="wiki-search-setup">
      <h3>Wiki search</h3>
      <p>
        Search finds wiki notes by their words. Semantic search also finds them by meaning, on this computer and
        offline, for every space.
      </p>
      {setup?.state === 'not_installed' && (
        <div className="pref-row">
          <Button variant="primary" onClick={install}>
            Install semantic search
          </Button>
          <span className="pv-muted">
            Downloads {size(setup.download_bytes)}, takes {size(setup.disk_bytes)} on disk.
          </span>
        </div>
      )}
      {setup?.state === 'installing' && (
        <p role="status">Installing… {setup.step}. This can take a few minutes.</p>
      )}
      {setup?.state === 'ready' && <p role="status">Semantic search is installed.</p>}
      {setup?.state === 'failed' && (
        <>
          <p role="alert">The install failed: {setup.error}</p>
          <div className="pref-row">
            <Button onClick={install}>Try again</Button>
          </div>
        </>
      )}
      {error && <p role="alert">{error}</p>}
    </section>
  )
}
