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
import { useContext } from 'react'
import { agentPictureUrl } from '../../api'
import { Button } from '../../ui/Button'
import { BackendContext } from '../backend/BackendProvider'
import { uiPathToApi } from '../files/spaceFilePaths'
import { fileKind, PREVIEW_BYTES, previewKind, shortName, sizeWords, type FileKind } from './fileCards'
import { FirstLines, Thumbnail, useSeen } from './FilePreview'
import { FilesContext } from './filesContext'
import { useStillComing } from './useStillComing'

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
 * A file that an agent made, as its answer names it. Its path alone gives its size, so nothing moves when
 * the list of files loads, or the file or its preview arrives. `label`: the answer's own words for it.
 * `live`: the turn that names it still runs.
 */
export function FileCard({
  path,
  label,
  live,
  open,
}: {
  path: string
  label?: string
  live?: boolean
  open: () => void
}) {
  const files = useContext(FilesContext)
  // Without a list, nobody knows yet. A deleted file that still has a draft has no revision.
  const file = files.find((doc) => doc.path === path && doc.revision !== '')
  const coming = useStillComing(live)
  const state = file ? 'here' : !files.length ? 'loading' : coming ? 'coming' : 'gone'
  const { kind, words } = fileKind(path)
  const Icon = state === 'coming' || state === 'gone' ? FileDashedIcon : ICONS[kind]
  const note = {
    here: file?.size === undefined ? '' : sizeWords(file.size),
    loading: 'Loading…',
    coming: 'Not there yet',
    gone: 'Not found',
  }[state]
  const spaceId = useContext(BackendContext).space?.id
  const preview = previewKind(path)
  const large = !!preview && (file?.size ?? 0) > PREVIEW_BYTES[preview]
  const [icon, seen] = useSeen<HTMLSpanElement>()
  // A card is only of a file in an agent's folder. The size makes a new address for a file that was made anew.
  const src =
    preview === 'picture' && seen && spaceId && file?.size !== undefined && !large
      ? `${agentPictureUrl(spaceId, uiPathToApi(path)!.path)}?v=${file.size}`
      : undefined
  return (
    <Button
      className="pv-file-card"
      data-state={state}
      data-preview={preview === 'lines' ? preview : undefined}
      data-path={path}
      title={label ? `${label}\n${path}` : path}
      onClick={open}
    >
      <span ref={icon} className="pv-file-card-icon" aria-hidden="true">
        <Icon size={20} />
        {src && <Thumbnail key={src} src={src} />}
      </span>
      <span className="pv-file-card-words">
        <bdi className="pv-file-card-name">{label ?? shortName(path)}</bdi>
        <span className="pv-file-card-about">
          {label && <bdi className="pv-file-card-file">{shortName(path)}</bdi>}
          <span>
            {label && ' · '}
            {[words, note].filter(Boolean).join(' · ')}
          </span>
        </span>
      </span>
      {preview === 'lines' && (
        <FirstLines spaceId={spaceId} file={file} gone={state === 'gone'} large={large} seen={seen} />
      )}
    </Button>
  )
}
