/*
 * The sample team drawn on the page. Shapes come from the app's character engine and the
 * colours are the app's agent colours, so each face is drawn exactly as the app draws it.
 */
import type { SilhouetteShapeId } from '../../web/src/character/silhouette'

export type AgentId = 'polvo' | 'mila' | 'pena' | 'pixel' | 'vero' | 'ayan'

export const CAST: Record<AgentId, { name: string; shape: SilhouetteShapeId; color: string }> = {
  polvo: { name: 'Polvo', shape: 'octopus', color: '#48cae4' },
  mila: { name: 'Mila', shape: 'bunny', color: '#ad9df8' },
  pena: { name: 'Pena', shape: 'bubble', color: '#ff8fb0' },
  pixel: { name: 'Pixel', shape: 'star', color: '#ffc247' },
  vero: { name: 'Vero', shape: 'cat', color: '#6fcf7f' },
  ayan: { name: 'Ayan', shape: 'mug', color: '#ff8a5c' },
}

export const TEAM: AgentId[] = ['polvo', 'mila', 'pena', 'pixel', 'vero', 'ayan']
