export function SpaceDialogLiveFields({
  rootPath,
  setRootPath,
}: {
  rootPath?: string
  setRootPath?: (v: string) => void
}) {
  return (
    <input
      autoFocus
      aria-label="Space folder path"
      placeholder="/Users/you/spaces/studio"
      value={rootPath ?? ''}
      onChange={(e) => setRootPath?.(e.target.value)}
    />
  )
}
