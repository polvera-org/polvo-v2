import { ImageBrokenIcon } from '@phosphor-icons/react'
import { useContext, useEffect, useState } from 'react'
import { agentPictureUrl } from '../../api'
import type { Doc } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { shortName } from '../chat/fileCards'
import { uiPathToApi } from './spaceFilePaths'
import './pictureView.css'

/** A picture in an agent's folder, at most as wide as the pane and never larger than its own size. */
export function PictureView({ doc, loadFile }: { doc: Doc; loadFile: (path: string) => Promise<void> }) {
  const spaceId = useContext(BackendContext).space?.id
  useEffect(() => {
    if (spaceId && doc.loaded === false) void loadFile(doc.path)
  }, [spaceId, doc.loaded, doc.path, loadFile])
  // A file that was read is read again when it changes, so its revision makes a new address.
  const src =
    spaceId && doc.revision
      ? `${agentPictureUrl(spaceId, uiPathToApi(doc.path)!.path)}?v=${encodeURIComponent(doc.revision)}`
      : undefined
  const [loaded, setLoaded] = useState(false)
  const [broken, setBroken] = useState<string>()
  const failed = !!src && broken === src
  const name = shortName(doc.path)
  return (
    <section className="pv-content" aria-label={name}>
      <div className="pv-file-bar">
        <span title={doc.path}>{doc.path}</span>
      </div>
      {failed ? (
        <div className="pv-content-empty" role="status">
          <ImageBrokenIcon size={24} />
          <strong>This picture can't be shown</strong>
          <span>The file is damaged, or it did not load.</span>
        </div>
      ) : (
        // Focus, so that the keyboard can scroll a tall one.
        <div className="pv-picture-view" role="group" aria-label="Picture" tabIndex={0}>
          {!loaded && <span role="status">Loading picture…</span>}
          {src && (
            <img
              src={src}
              alt={name}
              data-loading={!loaded || undefined}
              onLoad={() => setLoaded(true)}
              onError={() => {
                setLoaded(false)
                setBroken(src)
              }}
            />
          )}
        </div>
      )}
    </section>
  )
}
