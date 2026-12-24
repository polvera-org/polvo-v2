import { useEffect, useLayoutEffect, useReducer, useRef, type FocusEvent } from 'react'

/** How long a row must have stood still, in milliseconds, before a click on it counts. */
const MOMENT = 500

type Row = { id: string }
/** Where a row is on its page, and since when. */
type Place = { top: number; since: number }

/** The rows in the order that they had `before`, and the new ones after them. */
export function inOrder<T extends Row>(rows: T[], before: string[]): T[] {
  const place = new Map(before.map((id, at) => [id, at]))
  const of = ({ id }: Row) => place.get(id) ?? before.length
  return [...rows].sort((a, b) => of(a) - of(b))
}

/** The places of the rows now. One that is new, or that is not where it was, is there since `now`. */
export function placesOf(tops: [id: string, top: number][], before: Map<string, Place>, now: number) {
  return new Map(
    tops.map(([id, top]) => {
      const last = before.get(id)
      return [id, last && Math.abs(last.top - top) < 1 ? last : { top, since: now }]
    }),
  )
}

export const stoodStill = (place: Place | undefined, now: number) => !!place && now - place.since >= MOMENT

/**
 * Keeps a list that changes by itself from putting another row under a click. While the pointer or the focus
 * is in the list, or a change of the owner is on its way (`busy`), its rows keep their order. Without a
 * pointer that rests, as on a touch screen, and when what is above the list grows, rows can still move:
 * `hits` says whether a click may count.
 */
export function useRowsInPlace<T extends Row>(rows: T[], busy: boolean) {
  const ref = useRef<HTMLUListElement>(null)
  const last = useRef<{ ids: string[]; busy: boolean }>({ ids: [], busy: false })
  const places = useRef(new Map<string, Place>())
  const [, sortAgain] = useReducer((n: number) => n + 1, 0)

  // The button that was pressed loses the focus while its change is saved, so the answer keeps the order too.
  const held = busy || last.current.busy || ref.current?.matches(':hover, :focus-within')
  const shown = held ? inOrder(rows, last.current.ids) : rows

  const page = () => ref.current?.closest('.extension-page')
  const measure = () => {
    const top = page()?.getBoundingClientRect().top ?? 0
    const tops = [...(ref.current?.children ?? [])].map((row, at): [string, number] => [
      last.current.ids[at],
      row.getBoundingClientRect().top - top,
    ])
    places.current = placesOf(tops, places.current, performance.now())
  }
  useLayoutEffect(() => {
    last.current = { ids: shown.map(({ id }) => id), busy }
    measure()
  })
  // What is above the list can grow without a render of the list, and a window can change its size.
  const some = rows.length > 0
  useEffect(() => {
    const around = page()
    if (!around) return
    const resized = new ResizeObserver(measure)
    resized.observe(around)
    return () => resized.disconnect()
  }, [some])

  return {
    shown,
    list: {
      ref,
      onPointerLeave: sortAgain,
      onBlur: (e: FocusEvent) => {
        if (!e.currentTarget.contains(e.relatedTarget)) sortAgain()
      },
    },
    /** A key goes to the row that has the focus, wherever that is: its click has no `detail`. */
    hits: (id: string, click: { detail: number }) =>
      click.detail === 0 || stoodStill(places.current.get(id), performance.now()),
  }
}
