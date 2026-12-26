import {
  FileArchiveIcon,
  FileAudioIcon,
  FileCodeIcon,
  FileCsvIcon,
  FileDashedIcon,
  FileDocIcon,
  FileHtmlIcon,
  FileIcon,
  FileMdIcon,
  FilePdfIcon,
  FilePptIcon,
  FileTextIcon,
  FileVideoIcon,
  ImageIcon,
} from '@phosphor-icons/react'
import { useContext, useEffect, useState } from 'react'
import { Button } from '../../ui/Button'
import { fileKind, shortName, sizeWords, type FileKind } from './fileCards'
import { FilesContext } from './filesContext'

const ICONS: Record<FileKind, typeof FileIcon> = {
  markdown: FileMdIcon,
  text: FileTextIcon,
  pdf: FilePdfIcon,
  picture: ImageIcon,
  sheet: FileCsvIcon,
  document: FileDocIcon,
  slides: FilePptIcon,
  archive: FileArchiveIcon,
  video: FileVideoIcon,
  audio: FileAudioIcon,
  page: FileHtmlIcon,
  code: FileCodeIcon,
  file: FileIcon,
}

/**
 * A file that an agent made, as its answer names it. It has one size in every state, so nothing moves
 * when the list of files loads or the file arrives. `live`: the turn that names it still runs.
 */
export function FileCard({ path, live, open }: { path: string; live?: boolean; open: () => void }) {
  const files = useContext(FilesContext)
  // Without a list, nobody knows yet. A deleted file that still has a draft has no revision.
  const file = files.find((doc) => doc.path === path && doc.revision !== '')
  // The list of files reloads after the turn has ended, so wait for it before saying that nothing came.
  const [settled, setSettled] = useState(!live)
  useEffect(() => {
    if (live) return setSettled(false)
    const timer = setTimeout(() => setSettled(true), 2000)
    return () => clearTimeout(timer)
  }, [live])
  const state = file ? 'here' : !files.length ? 'loading' : live || !settled ? 'coming' : 'gone'
  const { kind, words } = fileKind(path)
  const Icon = state === 'coming' || state === 'gone' ? FileDashedIcon : ICONS[kind]
  const note = {
    here: file?.size === undefined ? '' : sizeWords(file.size),
    loading: 'Loading…',
    coming: 'Not there yet',
    gone: 'Not found',
  }[state]
  return (
    <Button className="pv-file-card" data-state={state} title={path} onClick={open}>
      <span className="pv-file-card-icon" aria-hidden="true">
        <Icon size={20} />
      </span>
      <span className="pv-file-card-words">
        <bdi className="pv-file-card-name">{shortName(path)}</bdi>
        <span className="pv-file-card-about">{[words, note].filter(Boolean).join(' · ')}</span>
      </span>
    </Button>
  )
}
