export function AccountEditorSubscription({
  fee,
  setFee,
  day,
  setDay,
  open,
}: {
  fee: number
  setFee: (v: number) => void
  day: number
  setDay: (v: number) => void
  open?: boolean
}) {
  return (
    <details open={open}>
      <summary>Subscription cost</summary>
      <div className="pref-stack">
        <div className="form-row">
          <label>
            Monthly fee (USD)
            <input type="number" min="0" max="9999" step="0.01" value={fee} onChange={(e) => setFee(+e.target.value)} />
          </label>
          <label>
            Billing day
            <input type="number" required min="1" max="31" value={day} onChange={(e) => setDay(+e.target.value)} />
          </label>
        </div>
        <p>Counted once in Overview for the space that added this account.</p>
      </div>
    </details>
  )
}