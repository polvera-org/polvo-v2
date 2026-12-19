import type { SpaceAppViewProps } from './SpaceAppView.types'

export function spaceAppWorkspaceShellProps(app: SpaceAppViewProps['app']) {
  return {
    hidden: app.page !== 'Workspace',
    drawer: app.drawer,
    setDrawer: app.setDrawer,
    left: app.left,
    setLeft: app.setLeft,
    right: app.right,
    setRight: app.setRight,
    widths: app.widths,
    setWidths: app.setWidths,
    resize: app.resize,
    agents: app.agents,
    chats: app.chats,
    open: app.open,
    focus: app.focus,
    toggle: app.toggle,
    select: app.select,
    choose: app.choose,
    go: app.go,
    width: app.width,
    docs: app.docs,
    request: app.request,
    onFocus: app.onFocus,
    createSkill: app.createSkill,
    save: app.save,
    record: app.record,
    loadFile: app.loadFile,
    reloadFile: app.reloadFile,
    createFile: app.createFile,
  }
}
