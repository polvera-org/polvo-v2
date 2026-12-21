import { BookOpenIcon } from '@phosphor-icons/react'
import type { ContentProps } from '../../app/Content'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import type { Agent, Doc, Open } from '../../shared/model'

/** The wiki of a space: its files, the graph of its links, and the open note. */
export function WikiPage({
  frame,
}: {
  frame: PageFrame
  spaceId: string
  agents: Agent[]
  docs: Doc[]
  filesError: string | null
  open: Open
} & Pick<ContentProps, 'save' | 'loadFile' | 'createFile'>) {
  return (
    <SidePage frame={frame} label="Notes" list={null} showDetail={false}>
      <section>
        <DetailBar>
          <strong>Wiki</strong>
        </DetailBar>
        <PageEmpty icon={<BookOpenIcon />} title="Wiki" />
      </section>
    </SidePage>
  )
}
