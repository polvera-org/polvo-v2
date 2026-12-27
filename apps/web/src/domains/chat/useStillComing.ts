import { useEffect, useState } from 'react'

/**
 * Whether a file that is not there may still come: its turn runs (`live`), or has only just ended. The list of
 * files reloads after that, so wait for it before saying that nothing came.
 */
export function useStillComing(live?: boolean) {
  const [settled, setSettled] = useState(!live)
  useEffect(() => {
    if (live) return setSettled(false)
    const timer = setTimeout(() => setSettled(true), 2000)
    return () => clearTimeout(timer)
  }, [live])
  return !!live || !settled
}
