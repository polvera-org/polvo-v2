import { FormsError } from './client'

export type Failure = 'joined' | 'held' | 'expired' | 'email' | 'tooMany' | 'refused' | 'failed'

/** What a failed save means for the visitor. */
export function failureOf(error: unknown, hasToken: boolean, step: number): Failure {
  const status = error instanceof FormsError ? error.status : undefined
  /* the email is on the list already: say so kindly, nothing to retry */
  if (error instanceof FormsError && error.code === 'already_joined') return 'joined'
  /* steps go out in order, so the server already holds this one (a lost reply): carry on as if
     it had just saved */
  if (status === 409 && hasToken) return 'held'
  /* the submission expired: start a new one from the email */
  if (status === 410) return 'expired'
  /* the server would not take the email the page let through */
  if (status === 422 && step === 1) return 'email'
  if (status === 429) return 'tooMany'
  /* the server said no (403 origin, 422 answers, 409 with no submission): retrying won't help */
  if (status !== undefined && status < 500) return 'refused'
  /* no answer at all (lost connection, timeout), or the server broke: worth another try */
  return 'failed'
}
