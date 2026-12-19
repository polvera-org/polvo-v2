import { Fragment } from 'react'
import type { Tab } from './tree'
import type { PaneLayoutHost } from './WorkspacePaneLayout'
import { WorkspaceTabGroupHeader, WorkspaceTabRow } from './WorkspaceTabStripParts'

export function workspacePaneTabView(ctx: PaneLayoutHost & { active: Tab | undefined }) {
  return function tabView(t: Tab, index: number) {
    const g = t.group
    const hidden = ctx.folded.includes(g)
    const selected = t === ctx.active
    return (
      <Fragment key={t.id}>
        <WorkspaceTabGroupHeader ctx={ctx} t={t} index={index} g={g} hidden={hidden} />
        {!hidden && <WorkspaceTabRow ctx={ctx} t={t} selected={selected} />}
      </Fragment>
    )
  }
}