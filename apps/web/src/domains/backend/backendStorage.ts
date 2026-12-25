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
  try {
    if (!id) localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, JSON.stringify(id))
  } catch {
    // The storage is full or refused: the next visit does not know this one.
  }
}
