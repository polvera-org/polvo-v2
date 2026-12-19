import type { Doc } from '../../shared/model'
import type { ContentProps } from './Content'

export type FileViewProps = Pick<
  ContentProps,
  'agents' | 'docs' | 'open' | 'save' | 'header' | 'createFile'
> & {
  doc: Doc
  loadFile?: (path: string) => Promise<void>
  onReloadFile?: (path: string) => Promise<void>
}