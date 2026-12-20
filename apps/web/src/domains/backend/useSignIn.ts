import { useCallback } from 'react'
import { mapUnknownError, setUpPassword, signIn, type MappedApiError } from '../../api'

/** Signs in with the password, or on the first run sets it with the pairing code. */
export function useSignIn(
  isSigningIn: boolean,
  setIsSigningIn: (v: boolean) => void,
  setError: (e: MappedApiError | null) => void,
  refresh: () => Promise<void>,
) {
  return useCallback(
    async (password: string, code?: string): Promise<boolean> => {
      if (!password || isSigningIn) return false
      setIsSigningIn(true)
      setError(null)
      try {
        if (code === undefined) await signIn(password)
        else await setUpPassword(code, password)
        await refresh()
        return true
      } catch (err) {
        setError(mapUnknownError(err))
        return false
      } finally {
        setIsSigningIn(false)
      }
    },
    [isSigningIn, refresh, setError, setIsSigningIn],
  )
}
