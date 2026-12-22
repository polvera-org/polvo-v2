import { useEffect, useState } from 'react'
import { isPicture } from './FileChips'

/** A URL for each picture not sent yet, so the composer shows it. Each lives as long as its file is there. */
export function usePictureUrls(files: File[]): Map<File, string> {
  const [urls, setUrls] = useState(() => new Map<File, string>())
  useEffect(() => {
    const next = new Map(files.filter((file) => isPicture(file.name)).map((file) => [file, URL.createObjectURL(file)]))
    setUrls(next)
    return () => next.forEach((url) => URL.revokeObjectURL(url))
  }, [files])
  return urls
}
