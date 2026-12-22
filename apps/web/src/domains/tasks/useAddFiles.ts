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
    setFailed([])
    setAdding((all) => [...all, ...files])
    for (const file of files) {
      const fail = (why: string, retry: boolean) => setFailed((all) => [...all, { file, why, retry }])
      if (file.size > maxSize) fail('It is larger than 25 MB.', false)
      else
        try {
          const { name } = await addTaskFile(spaceId, id, file)
          // The list of files hears about it later.
          await loadFile(`${taskFolder(id)}files/${name}`)
          addLink(name, `files/${name}`)
        } catch (err) {
          fail(err instanceof Error ? err.message : '', true)
        }
      setAdding((all) => all.filter((other) => other !== file))
    }
  }
  return { adding, failed, add, dismiss: () => setFailed([]) }
}
