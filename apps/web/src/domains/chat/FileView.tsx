import type { FileViewProps } from './FileView.types'
import { FileViewForm } from './FileViewForm'

export function FileView(props: FileViewProps) {
  return <FileViewForm {...props} />
}
