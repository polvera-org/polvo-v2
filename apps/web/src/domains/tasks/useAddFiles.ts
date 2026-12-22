import { useState } from 'react'
import { addTaskFile } from '../../api'
import { taskFolder } from './useTasks'

/** Puts a link in the description. */
export type AddLink = (name: string, href: string) => void

const maxSize = 25 << 20

/** Uploads files to the folder of a task, one after the other, and links each one in the description. */
export function useAddFiles({
  spaceId,
  id,
  loadFile,
  placeLinks,
}: {
  spaceId: string
  id: string
  loadFile: (path: string) => Promise<void>
  /** Called when the upload starts: the links go where the caret is then. */
  placeLinks: () => AddLink
}) {
  const [adding, setAdding] = useState<File[]>([])
  const [failed, setFailed] = useState<{ file: File; why: string; retry: boolean }[]>([])
  const add = async (files: File[]) => {
    if (!files.length) return
    const addLink = placeLinks()
    // One that is tried again. What else failed stays until it is dismissed.
    setFailed((all) => all.filter(({ file }) => !files.includes(file)))
    setAdding((all) => [...all, ...files])
    for (const file of files) {
      const fail = (why: string, retry: boolean) => setFailed((all) => [...all, { file, why, retry }])
      const upload = () =>
        addTaskFile(spaceId, id, file).catch((err) => fail(err instanceof Error ? err.message : '', true))
      const added = file.size > maxSize ? fail('It is larger than 25 MB.', false) : await upload()
      if (added) {
        // The list of files hears about it later.
        await loadFile(`${taskFolder(id)}files/${added.name}`)
        addLink(added.name, `files/${added.name}`)
      }
      setAdding((all) => all.filter((other) => other !== file))
    }
  }
  return { adding, failed, add, dismiss: () => setFailed([]) }
}
