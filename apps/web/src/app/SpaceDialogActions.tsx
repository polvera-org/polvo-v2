import type { Modal } from './SpaceDialogs'

export function SpaceDialogActions({
  modal,
  liveSpace,
  duplicateSpace,
  clean,
  validPath,
  path,
  rootPath,
}: {
  modal: Modal
  liveSpace: boolean
  duplicateSpace: boolean
  clean: string
  validPath: boolean
  path: string
  rootPath?: string
}) {
  return (
    <>
      <p>
        {modal === 'Add space'
          ? liveSpace
            ? 'Create a new folder or open an existing Polvo space.'
            : duplicateSpace
              ? 'A space with that name already exists.'
              : 'Start with Polvo and a blank wiki in this browser.'
          : modal === 'New file'
            ? clean && !validPath
              ? 'Choose a unique file path.'
              : path
            : 'You can customize this agent in Settings.'}
      </p>
      <button
        className="primary"
        disabled={
          liveSpace
            ? !rootPath?.trim()
            : !clean || (modal === 'New file' && !validPath) || (modal === 'Add space' && duplicateSpace)
        }
      >
        {liveSpace ? 'Create or open' : 'Create'}
      </button>
    </>
  )
}
