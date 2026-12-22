import { CircleNotchIcon, GlobeSimpleIcon, PaperclipIcon } from '@phosphor-icons/react'
import { useMemo, useRef } from 'react'
import { taskPictureUrl, type ProjectBindingInfo } from '../../api'
import type { Doc, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { SearchSelect } from '../../ui/SearchSelect'
import { FileChips, isPicture, type ChipFile } from '../chat/FileChips'
import { NotUploaded } from './TaskErrors'
import { filesOfTask, linkTo } from './taskLinks'
import type { AddLink, useAddFiles } from './useAddFiles'
import { commentsPath, taskPath } from './useTasks'

/** What belongs to a task: what its description links to, and the files in its folder. */
export function TaskFiles({
  spaceId,
  id,
  body,
  docs,
  projects,
  open,
  upload,
  placeLinks,
}: {
  spaceId: string
  id: string
  /** The description. */
  body: string
  docs: Doc[]
  projects: ProjectBindingInfo[]
  open: Open
  upload: ReturnType<typeof useAddFiles>
  placeLinks: () => AddLink
}) {
  const picker = useRef<HTMLInputElement>(null)
  const files = useMemo(() => filesOfTask(body, id, docs, projects), [body, id, docs, projects])
  const { adding, failed, add, dismiss } = upload
  const chips: ChipFile[] = files.map((file) => {
    if ('url' in file)
      return {
        name: file.name,
        icon: <GlobeSimpleIcon size={14} />,
        open: () => void window.open(file.url, '_blank', 'noopener'),
      }
    const { name, path, inFolder, missing } = file
    if (missing) return { name, note: 'Missing' }
    const src = inFolder && isPicture(name) ? taskPictureUrl(spaceId, id, inFolder) : undefined
    return { name, src, open: () => open({ kind: 'file', id: path }) }
  })
  for (const { name } of adding)
    chips.push({ name, note: 'Adding…', icon: <CircleNotchIcon size={14} className="task-adding" /> })
  const pictures = chips.filter(({ src }) => src)
  const others = chips.filter(({ src }) => !src)
  return (
    <section className="task-files" aria-label="Files and links">
      {failed.length > 0 && <NotUploaded files={failed} retry={(files) => void add(files)} dismiss={dismiss} />}
      {pictures.length > 0 && <FileChips label="Pictures" files={pictures} />}
      {others.length > 0 && <FileChips label="Files and links" files={others} />}
      <div className="task-files-tools">
        <Input
          hidden
          multiple
          ref={picker}
          type="file"
          aria-label="Files to add"
          onChange={(event) => {
            void add([...(event.target.files ?? [])])
            event.target.value = ''
          }}
        />
        <Button variant="quiet" onClick={() => picker.current?.click()}>
          <PaperclipIcon />
          Add file
        </Button>
        <LinkFile
          docs={docs.filter(({ path }) => path !== taskPath(id) && path !== commentsPath(id))}
          link={(path) => placeLinks()(path.split('/').at(-1)!, linkTo(path, id, projects))}
        />
      </div>
    </section>
  )
}

function LinkFile({ docs, link }: { docs: Doc[]; link: (path: string) => void }) {
  const options = useMemo(
    () =>
      docs.map(({ path }) => {
        const at = path.lastIndexOf('/')
        return { value: path, label: path.slice(at + 1), group: path.slice(0, at) }
      }),
    [docs],
  )
  return <SearchSelect compact label="Link a file" placeholder="Search files…" value="" options={options} change={link} />
}
