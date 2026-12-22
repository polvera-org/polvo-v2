import { useEffect, useRef, type RefObject } from 'react'
import type { TaskStatus } from '../../api'
import { pictureOf, spotOf, type Spots } from './useSlidingTasks'

/** How far the mouse goes before a press is a drag. */
const slack = 4
/** Near the edge of a column, it scrolls: this far from it, and at most this fast. */
const edge = 56
const speed = 0.9 // px per ms

type Column = {
  el: HTMLElement
  /** What scrolls. */
  area: HTMLElement
  status: TaskStatus
  /** Where its first card is, in the content of `area`. */
  top: number
  /** Its cards without the one that is dragged. */
  cards: { el: HTMLElement; id: string; size: number }[]
}

type Actions = {
  lift: () => void
  /** The card goes under the cards `above`. Without a place, it goes back. */
  land: (id: string, place?: { status: TaskStatus; above: string[] }) => void
}

/**
 * Drags cards between and in columns with a mouse, or with a finger on the handle of a card. A gap opens where the
 * card will land. React hears of it when it starts and when it ends, so the cards have to stay as they are between.
 *
 * A board has `[data-column]` columns, each with one `.task-cards` in an area that scrolls.
 */
export function useCardDrag(
  board: RefObject<HTMLElement | null>,
  spots: RefObject<Spots>,
  actions: Actions,
) {
  const latest = useRef(actions)
  useEffect(() => {
    latest.current = actions
  })

  useEffect(() => {
    const root = board.current!
    /** Puts the card back, or forgets a press that was no drag yet. */
    let stop = () => {}

    function press(down: PointerEvent) {
      const target = down.target as Element
      const card = target.closest<HTMLElement>('[data-task]')
      if (!card || !down.isPrimary || down.button || down.ctrlKey) return
      // A menu that is open closes first.
      if (target.closest('[popover]') || card.querySelector('[data-open]')) return
      if (down.pointerType !== 'mouse' && !target.closest('.task-more:has(> .task-grip)')) return
      stop()

      let drag: ReturnType<typeof start> | null = null
      const listeners = new AbortController()
      const on = <K extends keyof WindowEventMap>(name: K, react: (event: WindowEventMap[K]) => void) =>
        window.addEventListener(name, react, { capture: true, signal: listeners.signal })
      const end = (landed: boolean) => {
        listeners.abort()
        stop = () => {}
        drag?.end(landed)
      }
      stop = () => end(false)

      on('pointermove', (event) => {
        if (event.pointerId !== down.pointerId) return
        // The button was let go where the page could not see it.
        if (event.pointerType === 'mouse' && !event.buttons) return stop()
        if (!drag) {
          if (Math.hypot(event.clientX - down.clientX, event.clientY - down.clientY) < slack) return
          card.setPointerCapture(down.pointerId)
          drag = start(root, card, down, spots.current, latest)
        }
        drag.follow(event)
      })
      on('pointerup', (event) => {
        if (event.pointerId !== down.pointerId) return
        if (drag) {
          // The click of this release is not for the card.
          const swallow = (click: Event) => click.stopPropagation()
          window.addEventListener('click', swallow, { capture: true, once: true })
          setTimeout(() => window.removeEventListener('click', swallow, true))
        }
        end(true)
      })
      on('pointercancel', (event) => event.pointerId === down.pointerId && stop())
      on('keydown', (event) => {
        if (!drag) return
        event.preventDefault()
        event.stopPropagation()
        if (event.key !== 'Escape') return
        stop()
        card.querySelector<HTMLElement>('.task-name')?.focus({ preventScroll: true })
      })
    }

    root.addEventListener('pointerdown', press)
    return () => {
      root.removeEventListener('pointerdown', press)
      stop()
    }
  }, [board, spots])
}

function start(
  root: HTMLElement,
  card: HTMLElement,
  down: PointerEvent,
  spots: Spots,
  actions: RefObject<Actions>,
) {
  // Everything is where it belongs, so that it can be measured.
  for (const picture of root.querySelectorAll('.task-picture')) picture.remove()
  for (const animation of root.getAnimations({ subtree: true })) animation.finish()
  const list = card.parentElement!
  const gap = parseFloat(getComputedStyle(list).rowGap)
  const size = card.offsetHeight + gap
  const columns = [...root.querySelectorAll<HTMLElement>('[data-column]')].map((el): Column => {
    const cards = el.querySelector<HTMLElement>('.task-cards')!
    return {
      el,
      area: cards.offsetParent as HTMLElement,
      status: el.dataset.column as TaskStatus,
      top: cards.offsetTop,
      cards: [...cards.querySelectorAll<HTMLElement>('[data-task]')]
        .filter((el) => el !== card)
        .map((el) => ({ el, id: el.dataset.task!, size: el.offsetHeight + gap })),
    }
  })
  const home = columns.find(({ el }) => el.contains(card))!
  const homeAt = [...list.children].indexOf(card)

  const box = card.getBoundingClientRect()
  const picture = pictureOf(card, root)
  picture.classList.add('lifted')
  card.dataset.lifted = ''
  // Escape would draw a ring around it.
  card.querySelector<HTMLElement>(':focus')?.blur()
  root.dataset.dragging = ''
  actions.current.lift()

  let pointer = { x: down.clientX, y: down.clientY }
  let over = home
  let at = homeAt

  /** The column under the pointer or the nearest one, and the gap there that is nearest to the card. */
  function aim() {
    const away = ({ area }: Column) => {
      const { left, right } = area.getBoundingClientRect()
      return Math.max(left - pointer.x, pointer.x - right, 0)
    }
    const column = columns.reduce((best, next) => (away(next) < away(best) ? next : best))
    let place = 0
    if (column.status === 'done') {
      // Done tasks go by time: the newest is first.
      place = column === home ? homeAt : 0
    } else {
      const { area, cards } = column
      const y = box.top + pointer.y - down.clientY - area.getBoundingClientRect().top + area.scrollTop
      let top = column.top
      let nearest = Math.abs(top - y)
      for (const [i, card] of cards.entries()) {
        top += card.size
        if (Math.abs(top - y) >= nearest) break
        nearest = Math.abs(top - y)
        place = i + 1
      }
    }
    if (column === over && place === at) return
    over = column
    at = place
    show()
  }

  function show() {
    for (const column of columns) {
      const here = column === over
      column.el.toggleAttribute('data-over', here)
      // Room for the gap at the end.
      const room = column.el.querySelector<HTMLElement>('.task-cards')!
      room.style.marginBottom = here && column !== home ? `${size}px` : ''
      for (const [i, { el }] of column.cards.entries()) {
        const shift = (here && i >= at ? size : 0) - (column === home && i >= homeAt ? size : 0)
        el.style.transform = shift ? `translateY(${shift}px)` : ''
      }
    }
  }
  show()

  let last = performance.now()
  let frame = requestAnimationFrame(function scroll(now) {
    frame = requestAnimationFrame(scroll)
    const time = Math.min(now - last, 50)
    last = now
    // Only the way the pointer went: a card that is picked up near an edge stays there.
    const toward = (moved: number, before: number, after: number) => {
      const depth = moved < 0 ? before : after
      return Math.sign(moved) * Math.min(1, Math.max(0, (edge - depth) / edge)) * speed * time
    }
    const { top, bottom } = over.area.getBoundingClientRect()
    const { left, right } = root.getBoundingClientRect()
    over.area.scrollTop += toward(pointer.y - down.clientY, pointer.y - top, bottom - pointer.y)
    root.scrollLeft += toward(pointer.x - down.clientX, pointer.x - left, right - pointer.x)
    aim()
  })

  return {
    follow({ clientX: x, clientY: y }: PointerEvent) {
      pointer = { x, y }
      picture.style.transform = `translate(${x - down.clientX}px, ${y - down.clientY}px)`
      aim()
    },
    end(landed: boolean) {
      cancelAnimationFrame(frame)
      // The page was left.
      if (!root.isConnected) return
      const id = card.dataset.task!
      // From here everything slides to its new place, or back.
      for (const { cards } of columns) for (const { el, id } of cards) spots.set(id, spotOf(el))
      spots.set(id, { lifted: picture.getBoundingClientRect() })
      picture.remove()
      delete card.dataset.lifted
      delete root.dataset.dragging
      for (const { el, cards } of columns) {
        el.removeAttribute('data-over')
        el.querySelector<HTMLElement>('.task-cards')!.style.marginBottom = ''
        for (const { el } of cards) el.style.transform = ''
      }
      const moved = landed && (over !== home || at !== homeAt)
      actions.current.land(id, moved ? { status: over.status, above: over.cards.slice(0, at).map(({ id }) => id) } : undefined)
    },
  }
}
