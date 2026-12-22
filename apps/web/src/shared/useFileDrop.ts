import { useState, type DragEvent } from 'react'

/** Takes files that are dragged in from outside: tabs, chats, tasks and files of the workspace have their own drag and drop. */
export function useFileDrop(add: (files: File[]) => void) {
  const [dropping, setDropping] = useState(false)
  const onDrag = (event: DragEvent) => {
    if (!event.dataTransfer.types.includes('Files')) return
    event.preventDefault()
    event.stopPropagation()
    if (event.type === 'dragleave' && event.currentTarget.contains(event.relatedTarget as Node | null)) return
    setDropping(event.type === 'dragenter' || event.type === 'dragover')
    if (event.type === 'drop') add([...event.dataTransfer.files])
  }
  return { dropping, onDrag }
}
