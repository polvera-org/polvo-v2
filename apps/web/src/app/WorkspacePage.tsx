import { useEffect, useState, type CSSProperties, type PointerEvent } from 'react'
import { SidebarSimpleIcon } from '@phosphor-icons/react'
import { Content, type ContentProps } from './Content'
import { FilesSidebar } from '../domains/workspace/FilesSidebar'
import { Roster } from '../domains/workspace/Roster'
import { RailButton } from '../domains/workspace/sidebarShared'
import { Workspace, type WorkspaceRequest } from '../domains/workspace/Workspace'
import { type Chat, useStored, type Agent, type Doc, type Item } from '../shared/model'
import type { Modal } from './SpaceDialog'
import { Button } from '../ui/Button'

type Side = 'left' | 'right'
const defaultWidths = { left: 226, right: 244 }

/** Sidebars that push the workspace on a wide window and open over it on a narrow one. */
function useRails() {
  const [deskLeft, showLeft] = useStored('left', true)
  const [deskRight, showRight] = useStored('right', true)
  const [widths, setWidths] = useStored('widths', defaultWidths)
  const [width, setWidth] = useState(innerWidth)
  const [drawer, setDrawer] = useState<Side | null>(null)
  useEffect(() => {
    const onResize = () => {
      setWidth(innerWidth)
      setDrawer(null)
    }
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])

  function resize(e: PointerEvent<HTMLDivElement>, side: Side) {
    const grip = e.currentTarget
    grip.setPointerCapture(e.pointerId)
    const x = e.clientX,
      start = widths[side]
    grip.onpointermove = (ev) =>
      setWidths((w) => ({
        ...w,
        [side]: Math.max(
          184,
          Math.min(innerWidth * 0.3, 360, start + (ev.clientX - x) * (side === 'left' ? 1 : -1)),
        ),
      }))
    grip.onlostpointercapture = () => {
      grip.onpointermove = null
    }
  }
  const grip = (side: Side) => (
    <div
      className={`side-grip ${side}`}
      onPointerDown={(e) => resize(e, side)}
      onDoubleClick={() => setWidths({ ...widths, [side]: defaultWidths[side] })}
    />
  )

  return {
    compact: width <= 760,
    left: width <= 760 ? drawer === 'left' : deskLeft,
    right: width <= 1020 ? drawer === 'right' : deskRight,
    setLeft: (show: boolean) => (width <= 760 ? setDrawer(show ? 'left' : null) : showLeft(show)),
    setRight: (show: boolean) => (width <= 1020 ? setDrawer(show ? 'right' : null) : showRight(show)),
    drawer,
    setDrawer,
    grip,
    style: { '--left': widths.left + 'px', '--right': widths.right + 'px' } as CSSProperties,
  }
}

export function WorkspacePage({
  hidden,
  agents,
  chats,
  docs,
  filesError,
  focus,
  onFocus,
  request,
  open,
  openDialog,
  editAgent,
  ...files
}: {
  hidden: boolean
  agents: Agent[]
  chats: Chat[]
  docs: Doc[]
  filesError: string | null
  focus: Item | null
  onFocus: (item: Item | null) => void
  request: WorkspaceRequest | null
  open: (item: Item, split?: boolean, keep?: boolean, fresh?: boolean) => void
  openDialog: (modal: Modal) => void
  editAgent: (id: string) => void
} & Pick<ContentProps, 'save' | 'loadFile' | 'createFile'>) {
  const { compact, left, right, setLeft, setRight, drawer, setDrawer, grip, style } = useRails()
  useEffect(() => setDrawer(null), [request])
  return (
    <div className="work-shell" hidden={hidden} style={style}>
      {drawer && (
        <Button className="drawer-backdrop" aria-label="Close sidebar" onClick={() => setDrawer(null)} />
      )}
      {left && (
        <>
          <Roster
            agents={agents}
            chats={chats}
            open={open}
            focus={focus}
            add={() => openDialog('New agent')}
            close={() => setLeft(false)}
            fresh={(id) => open({ kind: 'chat', id }, false, false, true)}
            edit={(id) => {
              setDrawer(null)
              editAgent(id)
            }}
          />
          {grip('left')}
        </>
      )}
      <div className="stage">
        <Workspace
          chats={chats}
          compact={compact}
          search={() => openDialog('Find anything')}
          browseFiles={() => {
            setRight(true)
            requestAnimationFrame(() =>
              document.querySelector<HTMLButtonElement>('.explorer .tree-open')?.focus(),
            )
          }}
          agents={agents}
          docs={docs}
          request={request}
          onFocus={onFocus}
          leftEdge={
            !left && (
              <RailButton title="Show agents" click={() => setLeft(true)}>
                <SidebarSimpleIcon />
                <span className="rail-label">Agents</span>
              </RailButton>
            )
          }
          rightEdge={
            !right && (
              <RailButton title="Show files" click={() => setRight(true)}>
                <SidebarSimpleIcon mirrored />
                <span className="rail-label">Files</span>
              </RailButton>
            )
          }
          renderItem={(item, key, header, previewPlan, threadCreated) => (
            <Content
              {...files}
              previewPlan={previewPlan}
              threadCreated={threadCreated}
              item={item}
              paneKey={key}
              header={header}
              agents={agents}
              docs={docs}
              open={open}
            />
          )}
        />
      </div>
      {right && (
        <>
          {grip('right')}
          <FilesSidebar
            docs={docs}
            error={filesError}
            focus={focus}
            open={open}
            close={() => setRight(false)}
            create={() => openDialog('New file')}
          />
        </>
      )}
    </div>
  )
}
