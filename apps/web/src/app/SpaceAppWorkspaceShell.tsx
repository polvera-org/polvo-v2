import { SpaceAppLeftRail, SpaceAppRightRail } from './SpaceAppWorkspaceRails'
import { SpaceAppWorkspaceStage } from './SpaceAppWorkspaceStage'
import type { SpaceAppWorkspaceShellProps } from './SpaceAppWorkspaceShell.types'

export function SpaceAppWorkspaceShell(p: SpaceAppWorkspaceShellProps & { hidden?: boolean }) {
  return (
    <div className="work-shell" hidden={p.hidden}>
      {p.drawer && (
        <button className="drawer-backdrop" aria-label="Close sidebar" onClick={() => p.setDrawer(null)} />
      )}
      {p.left && (
        <SpaceAppLeftRail
          agents={p.agents}
          chats={p.chats}
          open={p.open}
          focus={p.focus}
          toggle={p.toggle}
          setLeft={p.setLeft}
          setDrawer={p.setDrawer}
          select={p.select}
          choose={p.choose}
          go={p.go}
          resize={p.resize}
          widths={p.widths}
          setWidths={p.setWidths}
        />
      )}
      <SpaceAppWorkspaceStage
        chats={p.chats}
        width={p.width}
        toggle={p.toggle}
        setRight={p.setRight}
        agents={p.agents}
        docs={p.docs}
        request={p.request}
        onFocus={p.onFocus}
        left={p.left}
        setLeft={p.setLeft}
        right={p.right}
        setRightPane={p.setRight}
        createSkill={p.createSkill}
        save={p.save}
        record={p.record}
        open={p.open}
        loadFile={p.loadFile}
        reloadFile={p.reloadFile}
        createFile={p.createFile}
      />
      {p.right && (
        <SpaceAppRightRail
          docs={p.docs}
          focus={p.focus}
          open={p.open}
          setRight={p.setRight}
          toggle={p.toggle}
          resize={p.resize}
          widths={p.widths}
          setWidths={p.setWidths}
        />
      )}
    </div>
  )
}

export type { SpaceAppWorkspaceShellProps }