import type { Attachment } from '../../api'

/** A message names its files as links on its last lines, so the agent reads where they are. */
export function withAttachments(text: string, files: Attachment[]): string {
  const links = files.map((file) => `[${file.name}](${file.path})`).join('\n')
  return [text, links].filter(Boolean).join('\n\n')
}

const LAST_LINK = /(?:^|\n+)\[([^\]\n]+)\]\(\/workspace\/attachments\/\1\)$/

/** The opposite of `withAttachments`. */
export function splitAttachments(message: string): { text: string; names: string[] } {
  const names: string[] = []
  let text = message
  for (let link = LAST_LINK.exec(text); link; link = LAST_LINK.exec(text)) {
    names.unshift(link[1])
    text = text.slice(0, link.index)
  }
  return { text, names }
}
