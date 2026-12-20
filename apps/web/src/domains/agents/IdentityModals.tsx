import { Avatar, shapeOf } from '../../shared/Avatar'
import { SILHOUETTE_SHAPES, SILHOUETTE_SHAPE_TABLE } from '../../character/silhouette'
import type { Agent } from '../../shared/model'
import { Sheet } from '../../shared/Preferences'
import { CustomColor } from './identityCustomColor'
import { Crop } from './identityCrop'
import { Button } from '../../ui/Button'

export function IdentityModals({
  agent,
  patch,
  sheet,
  show,
  image,
  setImage,
}: {
  agent: Agent
  patch: (p: Partial<Agent>) => void
  sheet: 'color' | 'shape' | null
  show: (v: 'color' | 'shape' | null) => void
  image?: ImageBitmap
  setImage: (v: ImageBitmap | undefined) => void
}) {
  return (
    <>
      {sheet === 'shape' && (
        <Sheet title="Change shape" close={() => show(null)}>
          <div className="shape-grid">
            {SILHOUETTE_SHAPES.map((shape) => {
              const name = SILHOUETTE_SHAPE_TABLE[shape].name
              return (
                <Button
                  key={shape}
                  aria-pressed={shapeOf(agent) === shape}
                  title={name}
                  aria-label={name}
                  onClick={() => {
                    patch({ shape })
                    show(null)
                  }}
                >
                  <Avatar agent={{ ...agent, shape }} size={44} />
                </Button>
              )
            })}
          </div>
        </Sheet>
      )}
      {sheet === 'color' && (
        <CustomColor
          initial={agent.color}
          close={() => show(null)}
          save={(color) => {
            patch({ color })
            show(null)
          }}
        />
      )}
      {image && (
        <Crop
          image={image}
          close={() => setImage(undefined)}
          save={(avatar) => {
            patch({ avatar })
            setImage(undefined)
          }}
        />
      )}
    </>
  )
}