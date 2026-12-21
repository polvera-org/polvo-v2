import { FolderIcon } from '@phosphor-icons/react'
import { DetailBar, PageEmpty, SidePage, type PageFrame } from '../../app/SidePage'
import type { Doc, Item, Open } from '../../shared/model'

/** The projects of a space, each with its files and history. */
export function ProjectsPage({
  frame,
}: {
  frame: PageFrame
  spaceId: string
  docs: Doc[]
  focus: Item | null
  open: Open
}) {
  return (
    <SidePage frame={frame} label="Projects" list={null} showDetail={false}>
      <section>
        <DetailBar>
          <strong>Projects</strong>
        </DetailBar>
        <PageEmpty icon={<FolderIcon />} title="Projects" />
      </section>
    </SidePage>
  )
}
