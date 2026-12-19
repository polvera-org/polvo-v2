const KEY = 'pv2.live-space'

export function readSelectedSpaceId(): string | null {
  try {
    const value = localStorage.getItem(KEY)
    return value ? (JSON.parse(value) as string) : null
  } catch {
    return null
  }
}

export function writeSelectedSpaceId(id: string | null) {
  if (!id) localStorage.removeItem(KEY)
  else localStorage.setItem(KEY, JSON.stringify(id))
}
