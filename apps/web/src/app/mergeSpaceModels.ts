import type { useSpaceOverlay } from './useSpaceOverlay'

export function mergeSpaceModels<T extends Record<string, unknown>>(
  proto: T,
  overlay: ReturnType<typeof useSpaceOverlay>,
) {
  return {
    ...proto,
    space: overlay.space || (proto.space as string),
    roster: overlay.agents,
    mainId: overlay.mainId,
    memberships: overlay.memberships,
    update: overlay.update,
    makeMain: overlay.makeMain,
    addAgent: overlay.addAgent,
    removeAgent: overlay.removeAgent,
    agents: overlay.agents,
    files: overlay.files,
    setFiles: overlay.setFiles,
    docs: overlay.docs,
    chats: overlay.chats,
    record: overlay.record,
    createSkill: overlay.createSkill,
    save: overlay.save,
    live: true,
    loading: overlay.loading,
    loadError: overlay.error
      ? typeof overlay.error === 'string'
        ? overlay.error
        : overlay.error.message
      : overlay.live.detailError?.message ?? null,
    loadFile: overlay.loadFile,
    reloadFile: overlay.reloadFile,
    createFile: overlay.createFile,
    defaultModel: overlay.defaultModel,
    setDefaultModel: overlay.setDefaultModel,
  }
}
