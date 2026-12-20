import { useEffect, useState } from 'react'
import type { Agent } from '../../shared/model'
import { IdentityAvatarControls } from './IdentityAvatarControls'
import { IdentityProfileFields } from './IdentityProfileFields'
import { IdentityModals } from './IdentityModals'

export function Identity({ agent, patch }: { agent: Agent; patch: (p: Partial<Agent>) => void }) {
  const [sheet, show] = useState<'color' | 'shape' | null>(null)
  const [image, setImage] = useState<ImageBitmap>()
  useEffect(() => () => image?.close(), [image])
  return (
    <section className="pref-identity">
      <IdentityAvatarControls
        agent={agent}
        patch={patch}
        onShowShape={() => show('shape')}
        onImage={setImage}
      />
      <IdentityProfileFields agent={agent} patch={patch} onCustomColor={() => show('color')} />
      <IdentityModals agent={agent} patch={patch} sheet={sheet} show={show} image={image} setImage={setImage} />
    </section>
  )
}
