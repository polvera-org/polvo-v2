export function MockChatComposeWarnings({ disconnected, handoff }: { disconnected: boolean; handoff: boolean }) {
  return (
    <>
      {disconnected && (
        <p className="pref-warning">
          Account disconnected. Select another model or reconnect in Credentials.
        </p>
      )}
      {handoff && (
        <p className="pref-warning">
          Harness changed. This chat will continue from a summary and may lose context.
        </p>
      )}
    </>
  )
}