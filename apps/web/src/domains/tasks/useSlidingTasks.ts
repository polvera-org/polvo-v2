import { useCallback, useLayoutEffect, useRef, type RefObject } from 'react'

/** Where a task was: in the content of the area that scrolls it, or on the screen if it was lifted out of it. */
type Spot = { area: Element | null; top: number } | { lifted: DOMRect }
export type Spots = Map<string, Spot>

const shiftOf = (row: Element) => new DOMMatrix(getComputedStyle(row).transform).m42
/** Where a task is seen now, also halfway a slide. */
export const spotOf = (row: HTMLElement): Spot => ({ area: row.offsetParent, top: row.offsetTop + shiftOf(row) })

/** A picture of a task above everything else, where nothing clips it. */
export function pictureOf(row: HTMLElement, board: Element): HTMLElement {
  const { left, top, width, height } = row.getBoundingClientRect()
  const picture = row.cloneNode(true) as HTMLElement
  for (const menu of picture.querySelectorAll('[popover]')) menu.remove()
  delete picture.dataset.task
  picture.classList.add('task-picture')
  picture.popover = 'manual'
  picture.inert = true
  picture.ariaHidden = 'true'
  picture.style.cssText = `left: ${left}px; top: ${top}px; width: ${width}px; height: ${height}px`
  board.append(picture)
  picture.showPopover()
  return picture
}

/**
 * Tasks slide from where they were to where they are now, whenever `rows` change. A task that goes to another
 * area, or was lifted, crosses over the page. While the list is hidden nothing slides, and its places are forgotten.
 */
export function useSlidingTasks(board: RefObject<HTMLElement | null>, ...rows: unknown[]) {
  const spots = useRef<Spots>(new Map())
  const slide = useCallback(() => {
    const before = spots.current
    spots.current = new Map()
    const style = getComputedStyle(board.current!)
    const timing = (time: string) => ({
      duration: parseFloat(style.getPropertyValue(time)) * 1000,
      easing: style.getPropertyValue('--ease'),
    })
    for (const row of board.current!.querySelectorAll<HTMLElement>('[data-task]')) {
      const id = row.dataset.task!
      const [area, top] = [row.offsetParent, row.offsetTop]
      if (!area) continue
      const old = before.get(id)
      spots.current.set(id, { area, top })
      const crossing = board.current!.querySelector(`[data-crossing="${CSS.escape(id)}"]`)
      if (crossing) {
        // It goes on from where it is seen, unless it is on its way to the right place.
        if (old && 'area' in old && old.area === area && old.top === top) continue
        const from = crossing.getBoundingClientRect()
        crossing.remove()
        cross(row, from, timing('--pop-time'))
      } else if (!old || !('lifted' in old || old.area?.isConnected)) {
        if (before.size) row.animate({ opacity: [0, 1] }, timing('--slide-time'))
      } else if ('lifted' in old) {
        cross(row, old.lifted, timing('--pop-time'))
      } else if (old.area !== area) {
        const [from, to] = [old.area!.getBoundingClientRect(), area.getBoundingClientRect()]
        const { left, width, height } = row.getBoundingClientRect()
        const y = from.top + old.top - old.area!.scrollTop
        cross(row, new DOMRect(from.left + left - to.left, y, width, height), timing('--slide-time'))
      } else if (Math.abs(old.top - top) >= 1) {
        const from = old.top + shiftOf(row) - top
        row.animate({ transform: [`translateY(${from}px)`, 'none'] }, timing('--slide-time'))
      }
    }

    function cross(row: HTMLElement, from: DOMRect, timing: KeyframeAnimationOptions) {
      const to = row.getBoundingClientRect()
      const picture = pictureOf(row, board.current!)
      picture.dataset.crossing = row.dataset.task
      const shadow = getComputedStyle(row).boxShadow
      // Hidden until the picture is gone. The end of the picture can come a frame late, so this lasts longer and is
      // cancelled there. No `fill`: a drag that finishes all animations has to show the row.
      const hidden = row.animate({ opacity: [0, 0] }, { duration: (timing.duration as number) + 1000 })
      picture.animate(
        {
          transform: [`translate(${from.left - to.left}px, ${from.top - to.top}px)`, 'none'],
          boxShadow: ['var(--shadow)', shadow],
        },
        timing,
      ).onfinish = () => {
        hidden.cancel()
        // A drag that starts meanwhile takes it away.
        if (!picture.isConnected) return
        picture.remove()
        row.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
      }
    }
  }, [board])
  useLayoutEffect(slide, rows)
  return { spots, slide }
}
