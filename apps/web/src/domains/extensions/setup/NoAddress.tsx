import { useState } from 'react'
import type { ExtensionInfo } from '../../../api'
import { Button } from '../../../ui/Button'
import { fadeIn } from '../../../ui/enter'
import '../../onboarding/onboarding.css'
import { Bar, Copy, Frame, type Way } from './pieces'

const GUIDE = 'https://github.com/polvera-org/polvo-v2/blob/main/docs/install.md'

/** The service cannot reach this Polvo: the space can only post, or the owner gives Polvo a public address first. */
export function NoAddress({
  extension: { title, webhook_url },
  way,
  post,
  reload,
}: {
  extension: ExtensionInfo
  way: Way
  post: () => void
  reload: () => Promise<void>
}) {
  const [want, setWant] = useState<'post' | 'answer'>()
  const [checked, setChecked] = useState<'checking' | 'none'>()
  return (
    <Frame
      way={{ ...way, stages: [] }}
      title={`What should ${title} do here?`}
      lead={
        webhook_url
          ? `The address of this Polvo is not HTTPS, and ${title} sends messages only to one that is.`
          : `This Polvo has no public address, so ${title} cannot send messages to it.`
      }
      said={checked === 'none' ? 'There is still no public address.' : undefined}
    >
      <div className="choice-pair">
        <Button className="choice" aria-pressed={want === 'post'} onClick={() => setWant('post')}>
          <strong>Only post</strong>
          <small>Agents write to {title}. Works now. You can add answers later.</small>
        </Button>
        <Button className="choice" aria-pressed={want === 'answer'} onClick={() => setWant('answer')}>
          <strong>Post and answer</strong>
          <small>People write to an agent in {title}. Needs a public address first.</small>
        </Button>
      </div>
      {want === 'answer' && (
        <section className="setup-card" ref={fadeIn}>
          <h3>Give Polvo a public address</h3>
          <ol className="setup-does">
            <li>
              <b>Get an address that starts with https://.</b> On a server, that is a domain: see{' '}
              <a className="link" href={GUIDE} target="_blank" rel="noopener noreferrer">
                how to install Polvo
              </a>
              . On your own computer, a tunnel service gives you one, and it works while the computer is on.
            </li>
            <li>
              <b>Start Polvo with it:</b>
              <Copy text="polvo --public-url https://polvo.example.com" label="Copy the command" />
            </li>
            <li>
              <b>Sign in at the new address</b> and open {title} here again.
            </li>
          </ol>
          <p>Anyone on the internet can then open the sign-in page of Polvo, so use a long password.</p>
        </section>
      )}
      <Bar close={way.close} hint={checked === 'none' ? 'There is still no public address.' : undefined}>
        {want === 'answer' ? (
          <Button
            variant="primary"
            disabled={checked === 'checking'}
            onClick={async () => {
              setChecked('checking')
              await reload()
              // With an address this page is gone by now.
              setChecked('none')
            }}
          >
            Check again
          </Button>
        ) : (
          <Button variant="primary" disabled={!want} onClick={post}>
            Continue
          </Button>
        )}
      </Bar>
    </Frame>
  )
}
