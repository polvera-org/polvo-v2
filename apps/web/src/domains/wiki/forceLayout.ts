/** A note of the graph as the layout moves it. The layout leaves a `fixed` point where it is. */
export type Point = { x: number; y: number; vx: number; vy: number; fixed?: boolean }
/** Two points that a line joins, by index. */
export type Edge = [number, number]

const REPEL = 700
const REACH = 500
const SPRING = 0.25
const LENGTH = 60
const GRAVITY = 0.03
const FRICTION = 0.6
/** Without a top speed, a hub with hundreds of links throws its notes out of sight. */
const MAX_SPEED = 24

/** Where the point `index` starts: a spiral, so that no two points share a place. */
export function start(index: number): Point {
  const radius = 16 * Math.sqrt(index + 0.5)
  const angle = index * 2.39996
  return { x: radius * Math.cos(angle), y: radius * Math.sin(angle), vx: 0, vy: 0 }
}

/** Moves every point once. `alpha` is the strength of the forces, from 1 down to 0. */
export function step(points: Point[], edges: Edge[], degree: number[], alpha: number) {
  for (let i = 0; i < points.length; i++) {
    const a = points[i]
    for (let j = i + 1; j < points.length; j++) {
      const b = points[j]
      let dx = b.x - a.x
      let dy = b.y - a.y
      let square = dx * dx + dy * dy
      if (square > REACH * REACH) continue
      if (square < 1) {
        dx = (i - j) % 2 ? 1 : -1
        dy = 0.5
        square = 1
      }
      const force = (REPEL * alpha) / square
      a.vx -= dx * force
      a.vy -= dy * force
      b.vx += dx * force
      b.vy += dy * force
    }
    a.vx -= a.x * GRAVITY * alpha
    a.vy -= a.y * GRAVITY * alpha
  }
  for (const [from, to] of edges) {
    const a = points[from]
    const b = points[to]
    const dx = b.x - a.x
    const dy = b.y - a.y
    const distance = Math.hypot(dx, dy) || 1
    // Weaker between two hubs, which many other lines hold already.
    const strength = (SPRING * alpha) / Math.max(1, Math.min(degree[from], degree[to]))
    const force = ((distance - LENGTH) / distance) * strength
    a.vx += dx * force
    a.vy += dy * force
    b.vx -= dx * force
    b.vy -= dy * force
  }
  for (const point of points) {
    if (point.fixed) {
      point.vx = point.vy = 0
      continue
    }
    point.vx = slow(point.vx)
    point.vy = slow(point.vy)
    point.x += point.vx
    point.y += point.vy
  }
}

function slow(speed: number) {
  return Math.max(-MAX_SPEED, Math.min(MAX_SPEED, speed * FRICTION))
}

/** Moves the points until they rest. It has no randomness: the same wiki always gives the same picture. */
export function settle(points: Point[], edges: Edge[], degree: number[]) {
  // A large wiki gets fewer steps, so that it never holds the page for long.
  const steps = Math.max(40, Math.min(300, Math.ceil(1e8 / (points.length ** 2 || 1))))
  for (let i = 0; i < steps; i++) step(points, edges, degree, 0.01 ** (i / steps))
}
