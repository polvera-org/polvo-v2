import { when } from '../overview/words'

export function When({ at }: { at: string }) {
  return (
    <time dateTime={at} title={new Date(at).toLocaleString()}>
      {when(Date.parse(at), Date.now())}
    </time>
  )
}
