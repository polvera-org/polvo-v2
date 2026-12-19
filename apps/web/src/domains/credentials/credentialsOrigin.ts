export function originFor(raw: string) {
  try {
    const u = new URL(raw)
    if (
      u.protocol === 'https:' &&
      u.pathname === '/' &&
      !u.search &&
      !u.hash &&
      !u.username &&
      !u.password
    )
      return u.origin
  } catch {}
  return ''
}
