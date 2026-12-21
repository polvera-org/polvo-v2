import { useEffect, useRef } from 'react'
import { CornersOutIcon, MinusIcon, PlusIcon } from '@phosphor-icons/react'
import { Button } from '../../ui/Button'
import { settle, start, step, type Edge, type Point } from './forceLayout'
import type { Graph, GraphNode } from './noteGraph'

/** The links of the wiki as a picture to pan, zoom and drag. `pick` gets the ID of a clicked note. */
export function WikiGraph({
  graph,
  current,
  pick,
}: {
  graph: Graph
  current: string | null
  pick: (id: string) => void
}) {
  const canvas = useRef<HTMLCanvasElement>(null)
  const drawing = useRef<Drawing>(null)
  const onPick = useRef(pick)
  onPick.current = pick

  useEffect(() => {
    const next = draw(canvas.current!, (id) => onPick.current(id))
    drawing.current = next
    return next.stop
  }, [])
  useEffect(() => drawing.current!.update(graph), [graph])
  useEffect(() => drawing.current!.choose(current), [current])

  return (
    <div
      className="wiki-graph"
      role="group"
      aria-label="Wiki graph"
      data-nodes={graph.nodes.length}
      data-links={graph.edges.length}
      data-current={current ?? undefined}
    >
      <canvas
        ref={canvas}
        role="img"
        aria-label={`Graph of ${graph.nodes.length - graph.missing} notes and ${graph.edges.length} links. The notes are listed under Notes.`}
        tabIndex={0}
      />
      <div className="wiki-graph-tools">
        <Button title="Zoom in" aria-label="Zoom in" onClick={() => drawing.current!.zoom(ZOOM)}>
          <PlusIcon />
        </Button>
        <Button title="Zoom out" aria-label="Zoom out" onClick={() => drawing.current!.zoom(1 / ZOOM)}>
          <MinusIcon />
        </Button>
        <Button title="Fit to screen" aria-label="Fit to screen" onClick={() => drawing.current!.fit()}>
          <CornersOutIcon />
        </Button>
      </div>
    </div>
  )
}

type Drawing = {
  update: (graph: Graph) => void
  choose: (id: string | null) => void
  zoom: (factor: number) => void
  fit: () => void
  stop: () => void
}

/** A node as it is drawn. `lit` and `named` fade between 0 and 1, for the dot and its name. */
type Dot = GraphNode & { at: Point; radius: number; name: string; width: number; lit: number; named: number }

/**
 * What the canvas shows: the graph point in its middle, and how much graph one pixel covers.
 * Moving all three at the same pace keeps the point under the pointer still during a zoom.
 */
type View = { x: number; y: number; unit: number }

const ZOOM = 1.4
const MIN_SCALE = 0.25
const MAX_SCALE = 4
/** The strength of the layout while a node is dragged, and after new notes arrive. */
const WARM = 0.3
const COOL = 0.01
const DIM = 0.2
const LINE = 0.35
const NAME_SIZE = 12

/** Draws on the canvas and listens to it until `stop`. Nothing runs while the picture rests. */
function draw(canvas: HTMLCanvasElement, pick: (id: string) => void): Drawing {
  const c = canvas.getContext('2d')!
  const still = matchMedia('(prefers-reduced-motion: reduce)')
  const dark = matchMedia('(prefers-color-scheme: dark)')
  const listening = new AbortController()
  const { signal } = listening

  let dots: Dot[] = []
  let edges: Edge[] = []
  let degree: number[] = []
  let shape = ''
  let near = new Map<Dot, Set<Dot>>()
  /** Who gets a name first, where two would overlap. */
  let byImportance: Dot[] = []
  let current: string | null = null

  let width = 0
  let height = 0
  let ratio = 0
  let view: View = { x: 0, y: 0, unit: 1 }
  let goal = view
  /** Until the user moves the picture, it keeps showing the whole wiki. */
  let whole = true

  let heat = 0
  let hover: Dot | null = null
  /** The dot whose surroundings are lit: under the mouse, or dragged. */
  let focus: Dot | null = null
  let dimmed = 0
  let mouse: { x: number; y: number } | null = null
  const fingers = new Map<number, { x: number; y: number }>()
  let press: { x: number; y: number; dot: Dot | null; dx: number; dy: number; moved: boolean } | null = null

  let frame = 0
  let last = 0
  let stepped = 0
  let colors = readColors()

  function readColors() {
    const style = getComputedStyle(canvas)
    const token = (name: string) => style.getPropertyValue(name).trim()
    return {
      surface: token('--surface'),
      muted: token('--muted'),
      text: token('--text'),
      sky: token('--sky'),
      accent: token('--accent'),
      font: `${NAME_SIZE}px ${style.fontFamily}`,
    }
  }

  const screenX = (x: number) => (x - view.x) / view.unit + width / 2
  const screenY = (y: number) => (y - view.y) / view.unit + height / 2
  const graphX = (x: number) => view.x + (x - width / 2) * view.unit
  const graphY = (y: number) => view.y + (y - height / 2) * view.unit

  function wholeView(): View {
    if (!dots.length) return { x: 0, y: 0, unit: 1 }
    const xs = dots.map((dot) => dot.at.x)
    const ys = dots.map((dot) => dot.at.y)
    const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
    // Room at the sides for the names, which are wider than the dots.
    const side = Math.min(72, width * 0.14)
    return {
      x: (left + right) / 2,
      y: (top + bottom) / 2,
      unit: Math.max(1 / 1.5, (right - left) / (width - 2 * side), (bottom - top) / Math.max(1, height - 96)),
    }
  }

  function zoomAt(x: number, y: number, factor: number) {
    // From the goal, so that quick turns of the wheel add up.
    const most = Math.max(1 / MIN_SCALE, wholeView().unit)
    const unit = Math.max(1 / MAX_SCALE, Math.min(most, goal.unit / factor))
    const dx = x - width / 2
    const dy = y - height / 2
    goal = { x: goal.x + dx * (goal.unit - unit), y: goal.y + dy * (goal.unit - unit), unit }
    whole = false
    wake()
  }

  function pan(dx: number, dy: number) {
    const move = (from: View) => ({ ...from, x: from.x - dx * view.unit, y: from.y - dy * view.unit })
    view = move(view)
    goal = move(goal)
    whole = false
    wake()
  }

  /** Brings the open note into the picture, if it is outside. */
  function reveal() {
    const dot = dots.find(({ id }) => id === current)
    if (!dot || !width || whole) return
    const x = (dot.at.x - goal.x) / goal.unit + width / 2
    const y = (dot.at.y - goal.y) / goal.unit + height / 2
    if (x < 30 || y < 30 || x > width - 30 || y > height - 30) goal = { ...goal, x: dot.at.x, y: dot.at.y }
  }

  function dotAt(x: number, y: number, reach: number) {
    let best: Dot | null = null
    let nearest = Infinity
    for (const dot of dots) {
      const distance = Math.hypot(screenX(dot.at.x) - x, screenY(dot.at.y) - y)
      if (distance <= Math.max(reach, dot.radius / view.unit + 2) && distance < nearest) {
        best = dot
        nearest = distance
      }
    }
    return best
  }

  function wake() {
    if (!frame && width) frame = requestAnimationFrame(tick)
  }

  function tick(now: number) {
    frame = 0
    const passed = last ? Math.min(50, now - last) : 16
    last = now
    if (heat > 0 && now - stepped > 12) {
      stepped = now
      step(
        dots.map((dot) => dot.at),
        edges,
        degree,
        heat,
      )
      if (!press?.moved || !press.dot) heat = heat * 0.95 < COOL ? 0 : heat * 0.95
    }
    if (whole) goal = wholeView()
    if (mouse && !press) hover = dotAt(mouse.x, mouse.y, 8)
    focus = press?.moved ? press.dot : hover
    canvas.style.cursor = press?.moved ? 'grabbing' : focus ? 'pointer' : 'grab'
    const moving = advance(still.matches ? 1 : 1 - Math.exp(-passed / 70))
    paint()
    if (moving || heat > 0) wake()
    // At rest. The next picture may come much later, and must not count this time.
    else last = 0
  }

  /** Moves the view and the fades a part of the way. Says whether something still moves. */
  function advance(part: number) {
    let moving = false
    const ease = (from: number, to: number, close: number) => {
      if (Math.abs(to - from) <= close) return to
      moving = true
      return from + (to - from) * part
    }
    const close = goal.unit * 0.2
    view = {
      x: ease(view.x, goal.x, close),
      y: ease(view.y, goal.y, close),
      unit: ease(view.unit, goal.unit, goal.unit * 0.001),
    }
    dimmed = ease(dimmed, focus ? 1 : 0, 0.01)
    const lit = focus && near.get(focus)!
    const named = withNames()
    for (const dot of dots) {
      dot.lit = ease(dot.lit, !lit || dot === focus || lit.has(dot) ? 1 : DIM, 0.01)
      dot.named = ease(dot.named, named.has(dot) ? 1 : 0, 0.01)
    }
    return moving
  }

  /** The dots that show their name: the closer the view the more, and never one name over another. */
  function withNames() {
    const around = focus && near.get(focus)!
    const boxes: [number, number, number, number][] = []
    const named = new Set<Dot>()
    const add = (dot: Dot, always: boolean) => {
      if (named.has(dot)) return
      const x = screenX(dot.at.x)
      const radius = dot.radius / view.unit
      const middle = screenY(dot.at.y)
      const y = middle + radius + 4
      if (x < -dot.width || x > width + dot.width || y < -NAME_SIZE || y > height + NAME_SIZE) return
      const box: [number, number, number, number] = [
        x - dot.width / 2 - 3,
        y - 1,
        x + dot.width / 2 + 3,
        y + NAME_SIZE + 2,
      ]
      const free = boxes.every(
        (other) => box[0] > other[2] || box[2] < other[0] || box[1] > other[3] || box[3] < other[1],
      )
      // Nor may the name of a lesser note cover this dot.
      boxes.push([x - radius, middle - radius, x + radius, middle + radius])
      if (!free && !always) return
      boxes.push(box)
      named.add(dot)
    }
    if (focus) add(focus, true)
    for (const dot of dots) if (dot.id === current) add(dot, true)
    if (around) for (const dot of byImportance) if (around.has(dot)) add(dot, false)
    // From near every name, from far only as many as leave the picture readable, the most linked first.
    const most = view.unit < 1 ? Infinity : (width * height) / 22_000
    for (const dot of byImportance) if (named.size < most) add(dot, false)
    return named
  }

  function paint() {
    if (!width) return
    c.setTransform(ratio, 0, 0, ratio, 0, 0)
    c.clearRect(0, 0, width, height)
    const chosen = dots.find(({ id }) => id === current)
    const centre = focus ?? chosen

    const lines = (hot: boolean) => {
      c.beginPath()
      for (const [from, to] of edges) {
        const [a, b] = [dots[from], dots[to]]
        if ((a === centre || b === centre) !== hot) continue
        c.moveTo(screenX(a.at.x), screenY(a.at.y))
        c.lineTo(screenX(b.at.x), screenY(b.at.y))
      }
      c.stroke()
    }
    c.lineWidth = Math.max(0.7, Math.min(1.4, 1 / view.unit))
    c.strokeStyle = colors.muted
    c.globalAlpha = LINE * (1 - (1 - DIM) * dimmed)
    lines(false)
    paintDots(
      dots.filter((dot) => dot.lit < 0.6),
      centre,
      chosen,
    )
    c.globalAlpha = 1
    c.lineWidth = 1.5
    c.strokeStyle = colors.sky
    if (centre) lines(true)
    paintDots(
      dots.filter((dot) => dot.lit >= 0.6),
      centre,
      chosen,
    )
  }

  function paintDots(some: Dot[], centre: Dot | undefined, chosen: Dot | undefined) {
    for (const dot of some) {
      const x = screenX(dot.at.x)
      const y = screenY(dot.at.y)
      const radius = Math.max(2, dot.radius / view.unit)
      c.beginPath()
      c.arc(x, y, radius, 0, 7)
      // Lines end at the dot, also where the dot is faint or hollow.
      c.globalAlpha = 1
      c.fillStyle = colors.surface
      c.fill()
      c.globalAlpha = dot.lit
      if (dot.missing) {
        const active = dot === centre
        c.setLineDash(radius > 4 ? [3, 2.5] : [])
        c.lineWidth = active ? 2 : 1.25
        c.strokeStyle = active ? colors.accent : colors.muted
        c.stroke()
        c.setLineDash([])
        continue
      }
      c.fillStyle = dot === chosen || dot === focus ? colors.sky : colors.muted
      c.fill()
      if (dot === chosen) {
        c.lineWidth = 2
        c.strokeStyle = colors.accent
        c.stroke()
      }
    }

    c.textAlign = 'center'
    c.textBaseline = 'top'
    c.lineJoin = 'round'
    c.lineWidth = 3
    c.strokeStyle = colors.surface
    const around = centre && near.get(centre)!
    for (const dot of some) {
      if (dot.named < 0.02) continue
      const x = screenX(dot.at.x)
      const y = screenY(dot.at.y) + Math.max(2, dot.radius / view.unit) + 5
      const strong = dot === chosen || dot === focus
      c.font = strong ? `600 ${colors.font}` : colors.font
      c.globalAlpha = dot.named * dot.lit
      c.strokeText(dot.name, x, y)
      c.fillStyle = strong || around?.has(dot) ? colors.text : colors.muted
      c.fillText(dot.name, x, y)
    }
  }

  function resize() {
    const first = !width
    const box = canvas.getBoundingClientRect()
    width = box.width
    height = box.height
    if (!width) return
    ratio = devicePixelRatio
    canvas.width = Math.round(width * ratio)
    canvas.height = Math.round(height * ratio)
    if (whole) goal = wholeView()
    else reveal()
    if (first && whole) {
      view = goal
      advance(1)
    }
    // A canvas is empty after it changes size, so paint before the browser shows it.
    paint()
    wake()
  }

  function measure() {
    c.font = colors.font
    for (const dot of dots) dot.width = c.measureText(dot.name).width
  }

  function release() {
    if (press?.dot) press.dot.at.fixed = false
    press = null
    wake()
  }

  const place = (e: MouseEvent) => {
    const box = canvas.getBoundingClientRect()
    return { x: e.clientX - box.left, y: e.clientY - box.top }
  }

  canvas.addEventListener(
    'pointerdown',
    (e) => {
      if (e.button) return
      canvas.setPointerCapture(e.pointerId)
      const at = place(e)
      fingers.set(e.pointerId, at)
      release()
      if (fingers.size > 1) return
      const dot = dotAt(at.x, at.y, e.pointerType === 'mouse' ? 8 : 22)
      const dx = dot ? dot.at.x - graphX(at.x) : 0
      const dy = dot ? dot.at.y - graphY(at.y) : 0
      press = { ...at, dot, dx, dy, moved: false }
    },
    { signal },
  )
  canvas.addEventListener(
    'pointermove',
    (e) => {
      const at = place(e)
      if (e.pointerType === 'mouse') mouse = at
      const before = fingers.get(e.pointerId)
      if (!before) return wake()
      fingers.set(e.pointerId, at)
      if (fingers.size === 2) {
        const other = [...fingers].find(([id]) => id !== e.pointerId)![1]
        const spread = (point: { x: number; y: number }) =>
          Math.max(10, Math.hypot(point.x - other.x, point.y - other.y))
        pan((at.x - before.x) / 2, (at.y - before.y) / 2)
        zoomAt((at.x + other.x) / 2, (at.y + other.y) / 2, spread(at) / spread(before))
        // Fingers are smooth already. The picture must stay under them.
        view = goal
        return
      }
      if (!press) return
      if (!press.moved && Math.hypot(at.x - press.x, at.y - press.y) <= 4) return
      press.moved = true
      if (!press.dot) return pan(at.x - before.x, at.y - before.y)
      const point = press.dot.at
      point.fixed = true
      point.x = graphX(at.x) + press.dx
      point.y = graphY(at.y) + press.dy
      whole = false
      if (!still.matches) heat = WARM
      wake()
    },
    { signal },
  )
  const lift = (e: PointerEvent) => {
    fingers.delete(e.pointerId)
    const clicked = e.type === 'pointerup' && press && !press.moved ? press.dot : null
    release()
    if (clicked) pick(clicked.id)
  }
  canvas.addEventListener('pointerup', lift, { signal })
  canvas.addEventListener('pointercancel', lift, { signal })
  canvas.addEventListener(
    'pointerleave',
    () => {
      mouse = hover = null
      wake()
    },
    { signal },
  )
  canvas.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault()
      const { x, y } = place(e)
      const turned = Math.max(-120, Math.min(120, e.deltaMode ? e.deltaY * 20 : e.deltaY))
      // A pinch on a trackpad comes as a wheel with small steps and the Control key.
      zoomAt(x, y, Math.exp(-turned * (e.ctrlKey ? 0.012 : 0.0025)))
    },
    { signal, passive: false },
  )
  canvas.addEventListener(
    'keydown',
    (e) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return
      if (e.key === 'ArrowLeft') pan(40, 0)
      else if (e.key === 'ArrowRight') pan(-40, 0)
      else if (e.key === 'ArrowUp') pan(0, 40)
      else if (e.key === 'ArrowDown') pan(0, -40)
      else if (e.key === '+' || e.key === '=') zoomAt(width / 2, height / 2, ZOOM)
      else if (e.key === '-') zoomAt(width / 2, height / 2, 1 / ZOOM)
      else if (e.key === '0') fit()
      else return
      e.preventDefault()
    },
    { signal },
  )

  const repaint = () => {
    colors = readColors()
    paint()
  }
  const themes = new MutationObserver(repaint)
  themes.observe(document.documentElement, { attributeFilter: ['data-theme'] })
  dark.addEventListener('change', repaint, { signal })
  const sizes = new ResizeObserver(resize)
  sizes.observe(canvas)
  document.fonts.addEventListener(
    'loadingdone',
    () => {
      measure()
      wake()
    },
    { signal },
  )

  function fit() {
    whole = true
    wake()
  }

  return {
    update(graph) {
      const known = new Map(dots.map((dot) => [dot.id, dot]))
      const fresh = !dots.length
      dots = graph.nodes.map((node, i) => ({
        lit: 1,
        named: 0,
        at: start(i),
        ...known.get(node.id),
        ...node,
        radius: Math.min(12, 4 + 1.5 * Math.sqrt(node.degree)),
        name: node.label.length > 28 ? node.label.slice(0, 27).trimEnd() + '…' : node.label,
        width: 0,
      }))
      edges = graph.edges
      degree = dots.map((dot) => dot.degree)
      near = new Map(dots.map((dot) => [dot, new Set()]))
      for (const [from, to] of edges) {
        const [a, b] = [dots[from], dots[to]]
        near.get(a)!.add(b)
        near.get(b)!.add(a)
        // A new note starts beside a note that it links to, or that links to it.
        for (const [added, other] of [
          [a, b],
          [b, a],
        ]) {
          if (!known.has(added.id) && known.has(other.id)) {
            added.at = { ...added.at, x: other.at.x + added.at.x / 20, y: other.at.y + added.at.y / 20 }
          }
        }
      }
      byImportance = [...dots].sort((a, b) => b.degree - a.degree)
      measure()

      const same = (dot: Dot | null) => dots.find(({ id }) => id === dot?.id) ?? null
      hover = same(hover)
      focus = same(focus)
      if (press) press.dot = same(press.dot)

      const next = JSON.stringify([dots.map(({ id }) => id), edges])
      if (next !== shape) {
        if (fresh || still.matches)
          settle(
            dots.map((dot) => dot.at),
            edges,
            degree,
          )
        else heat = WARM
      }
      shape = next
      if (fresh && width) {
        goal = view = wholeView()
        advance(1)
        paint()
      }
      wake()
    },
    choose(id) {
      current = id
      reveal()
      wake()
    },
    zoom: (factor) => zoomAt(width / 2, height / 2, factor),
    fit,
    stop() {
      listening.abort()
      themes.disconnect()
      sizes.disconnect()
      cancelAnimationFrame(frame)
    },
  }
}
