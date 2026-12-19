import { useCallback } from 'react'
import { mapUnknownError, pair, type MappedApiError } from '../../api'

export function useLivePairSubmit(
  isPairing: boolean,
  setIsPairing: (v: boolean) => void,
  setError: (e: MappedApiError | null) => void,
  refresh: () => Promise<void>,
) {
  return useCallback(
    async (code: string): Promise<boolean> => {
      const trimmed = code.trim()
      if (!trimmed || isPairing) return false
      setIsPairing(true)
      setError(null)
      try {
        await pair(trimmed)
        await refresh()
        return true
      } catch (err) {
        setError(mapUnknownError(err))
        return false
      } finally {
        setIsPairing(false)
      }
    },
    [isPairing, refresh, setError, setIsPairing],
  )
}
