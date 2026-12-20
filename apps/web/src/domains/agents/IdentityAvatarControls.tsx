import { useRef, useState } from 'react'
import { ShapesIcon, UploadSimpleIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'

export function IdentityAvatarControls({
  agent,
  patch,
  onShowShape,
  onImage,
}: {
  agent: Agent
  patch: (p: Partial<Agent>) => void
  onShowShape: () => void
  onImage: (bitmap: ImageBitmap) => void
}) {
  const [error, setError] = useState('')
  const input = useRef<HTMLInputElement>(null)
  async function upload(file?: File) {
    if (!file) return
    setError('')
    try {
      if (!['image/png', 'image/jpeg', 'image/webp'].includes(file.type) || file.size > 12 * 1024 * 1024)
        throw Error()
      onImage(await createImageBitmap(file))
    } catch {
      setError('Choose a valid PNG, JPEG or WebP up to 12 MB.')
    }
  }
  return (
    <div
      className="avatar-controls"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault()
        void upload(e.dataTransfer.files[0])
      }}
    >
      <Avatar agent={agent} size={116} framed />
      {!agent.avatar && (
        <Button variant="quiet" onClick={onShowShape}>
          <ShapesIcon size={16} />
          Change shape
        </Button>
      )}
      <Input
        hidden
        ref={input}
        aria-label="Avatar image"
        type="file"
        accept="image/png,image/jpeg,image/webp"
        onChange={(e) => {
          void upload(e.target.files?.[0])
          e.target.value = ''
        }}
      />
      <Button variant="link" onClick={() => input.current?.click()}>
        <UploadSimpleIcon />
        {agent.avatar ? 'Change avatar' : 'Upload your avatar'}
      </Button>
      {agent.avatar && (
        <Button variant="quiet" onClick={() => patch({ avatar: undefined })}>
          Restore character
        </Button>
      )}
      {error && <p role="alert">{error}</p>}
    </div>
  )
}