import { useEffect, useState } from 'react'
import { isPicture } from './FileChips'
import type { ComposerFile } from './useAttachments'

/** A URL for each picture not uploaded yet, so the composer shows it. Each lives as long as its file is there. */
export function usePictureUrls(files: ComposerFile[]): Map<ComposerFile, string> {
  const [urls, setUrls] = useState(() => new Map<ComposerFile, string>())
  useEffect(() => {
    const pictures = files.filter((file) => file instanceof File && isPicture(file.name)) as File[]
    const next = new Map(pictures.map((file) => [file, URL.createObjectURL(file)]))
    setUrls(next)
    return () => next.forEach((url) => URL.revokeObjectURL(url))
  }, [files])
  return urls
}
