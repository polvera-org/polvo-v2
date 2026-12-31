/** Which links of an answer are shown as a card, and what the card says and shows. */

import { splitFrontmatter } from '../../shared/markdown/frontmatter'
import { isPicture } from './FileChips'

type Hast = { type: string; tagName?: string; properties?: Record<string, unknown>; value?: string; children?: Hast[] }

const wordsOf = (node: Hast): string => node.value ?? node.children?.map(wordsOf).join('') ?? ''

/**
 * Marks the links that stand alone: all that a paragraph or a list item holds. A card in the middle of a
 * sentence would break it, so only these can become one. The mark is the link's words, which the card shows.
 */
export const markLoneLinks = () => (tree: Hast) => {
  const walk = (node: Hast) => {
    if (node.tagName === 'p' || node.tagName === 'li') {
      const [only, more] = node.children?.filter((child) => child.type !== 'text' || child.value?.trim()) ?? []
      if (only?.tagName === 'a' && !more) only.properties = { ...only.properties, dataAlone: wordsOf(only) }
    }
    node.children?.forEach(walk)
  }
  walk(tree)
}

/** Whether a file of the space is one that an agent made for the owner. */
export const isDeliverable = (path: string) => /^agents\/[^/]+\/deliverables\//.test(path)

/** The name of a file, without the time that agents put before it, as in `20261226-1840-report.md`. */
export const shortName = (path: string) => path.slice(path.lastIndexOf('/') + 1).replace(/^\d{8}-\d{4}-(?=[^.])/, '')

const KINDS = {
  markdown: ['Markdown', 'md markdown'],
  text: ['Text', 'txt log'],
  pdf: ['PDF', 'pdf'],
  picture: ['Picture', 'png jpg jpeg gif webp svg heic avif'],
  sheet: ['Spreadsheet', 'csv tsv xlsx xls ods'],
  document: ['Document', 'docx doc odt rtf'],
  slides: ['Presentation', 'pptx ppt odp key'],
  archive: ['Archive', 'zip tar gz tgz 7z'],
  video: ['Video', 'mp4 mov webm mkv'],
  audio: ['Audio', 'mp3 wav m4a ogg flac'],
  page: ['Web page', 'html htm'],
  code: ['Code', 'js jsx ts tsx py rs go java c cpp h rb sh sql css json yaml yml toml xml'],
  file: ['File', ''],
} as const
export type FileKind = keyof typeof KINDS

export function fileKind(path: string): { kind: FileKind; words: string } {
  const extension = /\.([^./]+)$/.exec(path)?.[1].toLowerCase()
  const kinds = Object.keys(KINDS) as FileKind[]
  const kind = kinds.find((key) => extension && KINDS[key][1].split(' ').includes(extension)) ?? 'file'
  return { kind, words: KINDS[kind][0] }
}

export function sizeWords(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`
  if (bytes < 999_500) return `${Math.round(bytes / 1000)} KB`
  return bytes < 999_950_000 ? `${(bytes / 1e6).toFixed(1)} MB` : `${(bytes / 1e9).toFixed(1)} GB`
}

/** What a card shows of the file itself. `undefined`: nothing, only the icon of its kind. */
export function previewKind(path: string): 'picture' | 'lines' | undefined {
  if (isPicture(path)) return 'picture'
  return ['markdown', 'text'].includes(fileKind(path).kind) ? 'lines' : undefined
}

/** A larger file is not loaded for its card. */
export const PREVIEW_BYTES = { picture: 2_000_000, lines: 100_000 }

/** The first lines of a text that are not empty, without the YAML at the top of a note. */
export function firstLines(text: string): string[] {
  return splitFrontmatter(text)
    .body.split('\n')
    .map((line) => line.trimEnd())
    .filter(Boolean)
    .slice(0, 3)
    .map((line) => line.slice(0, 200))
}
