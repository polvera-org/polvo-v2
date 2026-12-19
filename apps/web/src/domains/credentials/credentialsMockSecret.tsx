export function MockSecret({ label }: { label: string }) {
  return (
    <label>
      {label}
      <input
        aria-label={label}
        type="password"
        autoComplete="new-password"
        required
        placeholder="Enter a placeholder only"
      />
      <small>Simulation only. Don’t enter a real secret. This value is discarded.</small>
    </label>
  )
}
