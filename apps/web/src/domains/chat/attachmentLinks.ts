import type { Attachment } from '../../api'

/** A file that is already in the chat's folder: its name, and where the agent finds it. */
export type Uploaded = Pick<Attachment, 'name' | 'path'>

/** A message names its files as links on lines of their own after its text, so the agent reads where they are. */
export function withAttachments(text: string, files: Uploaded[]): string {
  const links = files.map((file) => `[${file.name}](${file.path})`).join('\n')
  return [text, links].filter(Boolean).join('\n\n')
}

const LINK = /^\[([^\]\n]+)\]\(\/workspace\/attachments\/\1\)$/

/**
 * The opposite of `withAttachments`. Messages that waited are sent as one, so the files of the
 * first are between the texts: a paragraph of nothing but such links is files, wherever it is.
 */
export function splitAttachments(message: string): { text: string; names: string[] } {
  const names: string[] = []
  const paragraphs = message.split('\n\n').filter((paragraph) => {
    const links = paragraph.split('\n').map((line) => LINK.exec(line)?.[1])
    if (links.some((name) => !name)) return true
    names.push(...(links as string[]))
    return false
  })
  return { text: paragraphs.join('\n\n'), names }
}

/** A file named by `splitAttachments`, to send again with another message. */
export const uploaded = (name: string): Uploaded => ({ name, path: `/workspace/attachments/${name}` })
