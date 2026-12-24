import { Fragment, useState } from 'react'
import { Button } from '../../ui/Button'
import { firstPart } from './words'

/** Plain text, of which a long one shows its first lines and the rest when asked. */
export function LongText({ text, code = false }: { text: string; code?: boolean }) {
  const [whole, setWhole] = useState(false)
  const first = firstPart(text)
  return (
    <>
      <div className={code ? 'trace-code' : 'trace-text'} data-folded={(first !== null && !whole) || undefined}>
        {whole ? text : (first ?? text)}
      </div>
      {first !== null && (
        <Button variant="link" className="trace-more" aria-expanded={whole} onClick={() => setWhole(!whole)}>
          {whole ? 'Show less' : 'Show all'}
        </Button>
      )}
    </>
  )
}

/** Names that came with a turn, such as `a.png, b.png`. None can turn the direction of the others. */
export function Names({ names }: { names: string[] }) {
  return names.map((name, n) => (
    <Fragment key={n}>
      {n > 0 && ', '}
      <bdi>{name}</bdi>
    </Fragment>
  ))
}
