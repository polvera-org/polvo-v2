import { useEffect, useRef, useState } from 'react'
import { readSpaceFile } from '../../api'
import type { Doc } from '../../shared/model'
import { uiPathToApi } from '../files/spaceFilePaths'
import { firstLines } from './fileCards'

/** Whether the element has been on screen, so that a long chat loads only what somebody looks at. */
export function useSeen<T extends Element>() {
  const ref = useRef<T>(null)
  const [seen, setSeen] = useState(false)
  useEffect(() => {
    if (seen) return
    const watch = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setSeen(true)
    })
    watch.observe(ref.current!)
    return () => watch.disconnect()
  }, [seen])
  return [ref, seen] as const
}

/** A picture over the icon of its card. The icon stays until it has loaded, and when it cannot. */
export function Thumbnail({ src }: { src: string }) {
  const [state, setState] = useState<'loading' | 'shown' | 'broken'>('loading')
  if (state === 'broken') return null
  return (
    <img
      src={src}
      alt=""
      decoding="async"
      data-shown={state === 'shown' || undefined}
      onLoad={() => setState('shown')}
      onError={() => setState('broken')}
    />
  )
}

/**
 * The text of a file that a card names, once `wanted`: `undefined` while it is read, `null` when it cannot
 * be. A file that is open in the app is taken from there. Another is read again when its size changes.
 */
function useText(spaceId: string | undefined, file: Doc | undefined, wanted: boolean) {
  const [read, setRead] = useState<{ path: string; text: string | null }>()
  const path = file?.path
  const size = file?.size
  const fetch = wanted && !file?.loaded
  useEffect(() => {
    if (!fetch || !spaceId || !path) return
    const ref = uiPathToApi(path)!
    let left = false
    void readSpaceFile(spaceId, ref.root, ref.path)
      .then(
        (answer) => answer.text ?? null,
        () => null,
      )
      .then((text) => !left && setRead({ path, text }))
    return () => {
      left = true
    }
  }, [fetch, spaceId, path, size])
  if (file?.loaded) return file.binary ? null : file.text
  return read && read.path === path ? read.text : undefined
}

/**
 * The first lines of a text file, as text: nothing in them is read as Markdown or HTML. It has one height in
 * every state. `file` is missing while the card does not have it, and `gone` says that none will come.
 */
export function FirstLines({
  spaceId,
  file,
  gone,
  large,
  seen,
}: {
  spaceId?: string
  file?: Doc
  gone: boolean
  large: boolean
  seen: boolean
}) {
  const text = useText(spaceId, file, seen && !!file && !large)
  const lines = typeof text === 'string' ? firstLines(text) : undefined
  const note = gone
    ? 'No preview'
    : large
      ? 'Too large to preview'
      : file && text === null
        ? 'No preview'
        : lines?.length === 0
          ? 'Empty file'
          : undefined
  return (
    <span className="pv-file-card-preview" aria-hidden="true">
      {note ? (
        <span className="pv-file-card-note">{note}</span>
      ) : lines && file ? (
        lines.map((line, index) => <bdi key={index}>{line}</bdi>)
      ) : (
        <>
          <span className="pv-file-card-bar" />
          <span className="pv-file-card-bar" />
        </>
      )}
    </span>
  )
}
