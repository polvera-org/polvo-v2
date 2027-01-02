import { useContext, useEffect, useRef, useState, type RefObject } from 'react'
import { ArrowSquareOutIcon } from '@phosphor-icons/react'
import {
  connectExtension,
  disconnectExtension,
  setUpExtension,
  updateSpace,
  type ExtensionInfo,
  type ExtensionSetup,
  type ExtensionSetupPart,
} from '../../../api'
import { BackendContext } from '../../backend/BackendProvider'
import { SecretField } from '../../credentials/SecretField'
import { Bone } from '../../../ui/Bone'
import { Button } from '../../../ui/Button'
import { Field } from '../../../ui/Field'
import { Input } from '../../../ui/Input'
import { ConfirmRemoval } from '../ConfirmRemoval'
import { alone, changing, draftOf, dropDraft, failureOf, keepDraft, sendDraft, type Draft } from '../drafts'
import { NoAddress } from './NoAddress'
import { Bar, Copy, Failed, Fold, Frame, Notice, Part, Waiting, Words, type Way } from './pieces'
import {
  begun,
  connectStates,
  given,
  judge,
  linkContent,
  linkTarget,
  missingOf,
  needsAddress,
  partsToPost,
  reachable,
  signingSecret,
} from './steps'

const COUNTS = ['No thing', 'One thing', 'Two things', 'Three things', 'Four things', 'Five things']
const because = (err: unknown) => (err instanceof Error ? err.message : 'Polvo did not answer.')

/** The first stage: everything to do in the other service, until the space is connected. */
export function Connect({
  spaceId,
  extension,
  setup,
  way,
  again,
  unasked,
  saved,
  reload,
  done,
}: {
  spaceId: string
  extension: ExtensionInfo
  setup: ExtensionSetup
  way: Way
  /** A field that the owner came back to give again. */
  again?: string
  unasked: RefObject<boolean>
  saved: (next: ExtensionInfo) => void
  reload: () => Promise<void>
  /** `last`: nothing comes after it. */
  done: (last: boolean) => void
}) {
  const { id, title } = extension
  const connected = extension.state === 'connected'
  const secret = signingSecret(extension)
  const [postOnly, setPostOnly] = useState(() => begun(extension) && !!secret && !secret.set && !reachable(extension))
  const [draft, setDraft] = useState(() => draftOf(spaceId, id))
  const [saving, setSaving] = useState<string>()
  const [wrong, setWrong] = useState<{ key: string; starts: string }>()
  /** The value was put into the field `from`, and is saved as `to`. */
  const [moved, setMoved] = useState<{ from: string; to: string }>()
  const [redo, setRedo] = useState(again)
  const [late, setLate] = useState(false)
  const [failure, setFailure] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [startingOver, setStartingOver] = useState(false)

  // The address comes first: what the owner makes in the other service holds it.
  const lacksAddress = extension.state === 'not_connected' && needsAddress(setup)
  const [addressError, setAddressError] = useState<string>()
  const [asking, setAsking] = useState(() => unasked.current && lacksAddress)
  const show = useRef(saved)
  show.current = saved
  const getAddress = async () => {
    setAsking(true)
    setAddressError(undefined)
    try {
      const next = await alone(spaceId, id, () => setUpExtension(spaceId, id, {}))
      // Without one, a page that was here before still asks, and its answer arrives here too.
      if (!next) return
      show.current(next)
    } catch (err) {
      setAddressError(because(err))
    }
    setAsking(false)
  }
  useEffect(() => {
    unasked.current = false
    if (asking) void getAddress()
  }, [])

  useEffect(() => {
    if (redo) document.querySelector<HTMLElement>('.setup [aria-current="step"] input')?.focus()
  }, [redo])

  const type = (next: Draft) => {
    setDraft(next)
    keepDraft(spaceId, extension, next)
    setWrong(undefined)
    setMoved(undefined)
  }
  const isSecret = (key: string) => extension.credentials.some((field) => field.key === key)
  const labelOf = (key: string) =>
    [...extension.credentials, ...extension.settings].find((field) => field.key === key)?.label ?? key
  const typed = (key: string) => (isSecret(key) ? draft.credentials[key] : draft.settings[key]) ?? ''

  /** Sends one value. What else was typed stays where it is. */
  async function save(key: string, value: string) {
    setSaving(key)
    const one: Draft = isSecret(key)
      ? { credentials: { [key]: value }, settings: {} }
      : { credentials: {}, settings: { [key]: value } }
    let running
    while ((running = changing(spaceId, id))) await running
    try {
      const next = await sendDraft(spaceId, extension, one, (change) => setUpExtension(spaceId, id, change))
      if (!next) return false
      saved(next)
      setRedo((now) => (now === key ? undefined : now))
      return true
    } catch {
      // The value stays in its field, and the reason is kept with it.
      return false
    } finally {
      setDraft(draftOf(spaceId, id))
      setSaving(undefined)
    }
  }

  /** The owner put a value into a field: it is saved at once, in the field that it belongs to. */
  async function take(key: string, value: string) {
    if (!value.trim() || saving) return
    const judged = judge(extension, key, value)
    if (judged.kind === 'wrong') return setWrong({ key, starts: judged.starts })
    if (judged.kind === 'fits') return void (await save(key, value))
    const { [key]: _, ...others } = draft.credentials
    type({ credentials: { ...others, [judged.key]: value }, settings: draft.settings })
    if (await save(judged.key, value)) setMoved({ from: key, to: judged.key })
  }

  const { detail, refresh } = useContext(BackendContext)
  const network = detail?.id !== spaceId || detail.network
  const [networkError, setNetworkError] = useState<string>()
  async function turnNetworkOn() {
    setNetworkError(undefined)
    try {
      await updateSpace(spaceId, { network: true })
      await refresh()
    } catch (err) {
      setNetworkError(because(err))
    }
  }

  async function go(last: boolean) {
    if (connected) return done(last)
    setFailure(undefined)
    setBusy(true)
    try {
      const next = await alone(spaceId, id, () => connectExtension(spaceId, id, {}))
      if (!next) return
      saved(next)
      done(last)
    } catch (err) {
      setFailure(because(err))
    } finally {
      setBusy(false)
    }
  }

  // It stays where it is whatever the page behind it shows, so what it says can be read.
  const question = startingOver && (
    <ConfirmRemoval
      title={`Start over with ${title}?`}
      action="Start over"
      remove={async () => {
        const sent = alone(spaceId, id, () => disconnectExtension(spaceId, id))
        if (!sent) throw new Error('Polvo is still saving. Try again in a moment.')
        await sent
        dropDraft(spaceId, id)
        setDraft(draftOf(spaceId, id))
        setPostOnly(false)
        setRedo(undefined)
        const fresh = needsAddress(setup)
        setAsking(fresh)
        await reload()
        if (fresh) void getAddress()
      }}
      close={() => setStartingOver(false)}
    >
      This deletes what you gave Polvo for {title}, and its address. What you made in {title} stays there, but works only
      with the new address.
    </ConfirmRemoval>
  )

  if (lacksAddress)
    return (
      <>
        <Frame
          way={way}
          title={`Connect ${title}`}
          lead={
            asking || addressError
              ? 'A moment: Polvo makes an address for this space.'
              : 'Not connected: this space has nothing saved for it.'
          }
        >
          {addressError ? (
            <Failed retry={() => void getAddress()}>
              <b>Polvo could not begin.</b> {addressError}
            </Failed>
          ) : asking ? (
            <div className="bones stack" aria-hidden>
              <Bone width="55%" at={0.1} />
              <Bone width="100%" height={38} at={0.2} />
              <Bone width="70%" at={0.3} />
            </div>
          ) : (
            <Bar close={way.close} leave="Not now">
              <Button variant="primary" onClick={() => void getAddress()}>
                Set up again
              </Button>
            </Bar>
          )}
        </Frame>
        {question}
      </>
    )
  if (needsAddress(setup) && !reachable(extension) && !postOnly)
    return <NoAddress extension={extension} way={way} post={() => setPostOnly(true)} reload={reload} />

  const parts = postOnly ? partsToPost(extension, setup) : setup.connect
  const states = connectStates(extension, parts, late).map((state, at) => {
    if (!redo) return state
    if (parts[at].fields.includes(redo)) return 'now'
    return state === 'now' ? 'later' : state
  })
  const address = postOnly ? undefined : extension.webhook_url
  const unchecked = parts.some((part) => part.address_check) && !extension.webhook_checked_at
  const last = postOnly || way.stages.length === 1
  const missing = missingOf(extension, parts)
  const unsent = [...Object.keys(draft.credentials), ...Object.keys(draft.settings)]
  const saveError = saving ? undefined : failureOf(spaceId, id)
  const first = states.indexOf('now')
  // More than one part can be open. A value that was not saved stands in one of them, or in the first.
  const holding = parts.findIndex((part, at) => states[at] === 'now' && part.fields.some((key) => unsent.includes(key)))
  const failedAt = holding < 0 ? first : holding
  const next = parts[first]?.title
  const said = [
    ...parts.flatMap((part, at) => (states[at] === 'done' ? [`${part.title}: done.`] : [])),
    next ? `Next: ${next}.` : 'You can go on.',
  ].join(' ')

  const field = (key: string) => {
    const info = [...extension.credentials, ...extension.settings].find((one) => one.key === key)
    if (!info) return null
    const settle = {
      onBlur: () => {
        if (!saveError) void take(key, typed(key))
      },
    }
    const hint = (
      <>
        {saving === key ? 'Saving…' : moved?.from === key ? (
          <span role="status">
            That was the {labelOf(moved.to)}. Polvo saved it as the {labelOf(moved.to)}. Now paste the {info.label}.
          </span>
        ) : (
          info.help && <Words text={info.help} />
        )}
      </>
    )
    if (!isSecret(key))
      return (
        <Field label={info.label} key={key}>
          <Input
            autoComplete="off"
            readOnly={saving === key}
            value={draft.settings[key] ?? ('value' in info ? info.value : '')}
            onChange={(event) => type({ ...draft, settings: { ...draft.settings, [key]: event.target.value } })}
            {...settle}
          />
          <small>{hint}</small>
        </Field>
      )
    return (
      <SecretField
        key={key}
        label={info.label}
        required={false}
        readOnly={saving === key}
        value={typed(key)}
        placeholder={given(extension, key) ? 'Saved. Paste a new one to replace it.' : 'prefix' in info ? info.prefix : ''}
        hint={hint}
        error={
          wrong?.key === key && (
            <>
              This is not the {info.label}: that starts with <b>{wrong.starts}</b>.
            </>
          )
        }
        onChange={(value) => type({ ...draft, credentials: { ...draft.credentials, [key]: value } })}
        // A pasted value is whole: it is saved without another click.
        onPaste={(event) => {
          event.preventDefault()
          const { selectionStart, selectionEnd, value } = event.currentTarget
          const pasted = event.clipboardData.getData('text').trim()
          const next = value.slice(0, selectionStart ?? value.length) + pasted + value.slice(selectionEnd ?? value.length)
          type({ ...draft, credentials: { ...draft.credentials, [key]: next } })
          void take(key, next)
        }}
        {...settle}
      />
    )
  }

  const give = (key: string) => {
    setLate(false)
    setRedo(key)
  }
  const waiting = (part: ExtensionSetupPart) => (
    <>
      {extension.webhook_refused_at && secret && (
        <Notice
          action={
            <Button variant="quiet" onClick={() => give(secret.key)}>
              Give it again
            </Button>
          }
        >
          <b>
            {title} asked, but the {secret.label} does not match.
          </b>{' '}
          Copy it again from {title}, then let {title} check once more.
        </Notice>
      )}
      <Waiting
        words={`Waiting for ${title}’s check…`}
        onLate={() => setLate(true)}
        // With a refused check, what is wrong is known already.
        late={
          !extension.webhook_refused_at && (
            <>
              <b>{part.help?.title ?? 'Nothing yet. Check these, in this order:'}</b>
              <Words text={part.help?.text ?? `${title} has exactly the address above, and can reach it from the internet.`} />
              {secret && (
                <div>
                  <Button variant="link" onClick={() => give(secret.key)}>
                    Give the {secret.label} again
                  </Button>
                </div>
              )}
              <p className="setup-dim">Polvo keeps waiting. You can go on with the next part meanwhile.</p>
            </>
          )
        }
      />
    </>
  )

  return (
    <>
      <Frame
        // For a space that only posts, nothing comes after this.
        way={postOnly ? { ...way, stages: [] } : way}
        title={`Connect ${title}`}
        said={said}
        lead={
          <>
            {postOnly
              ? `Agents and workflows of this space can then post to ${title}.`
              : `${COUNTS[parts.length] ?? `${parts.length} things`} to do in ${title}, in one visit. Polvo sees when each one is done.`}
            <span className="setup-phone">Easier on a computer: you can go on there, Polvo keeps your place.</span>
          </>
        }
      >
        {!network && (
          <Notice
            action={
              <Button variant="quiet" onClick={() => void turnNetworkOn()}>
                Turn it on
              </Button>
            }
          >
            <b>The network of this space is off.</b> Without it, agents cannot reach {title}. Turning it on lets every
            agent of this space reach the internet.
            {networkError && <span role="alert"> {networkError}</span>}
          </Notice>
        )}
        <ol className="setup-parts">
          {parts.map((part, at) => {
            const target = part.link && linkTarget(part.link, address)
            const content = part.link && linkContent(part.link, address)
            const key = part.fields[0]
            return (
              <Part
                key={part.title}
                n={at + 1}
                state={states[at]}
                title={part.title}
                aside={
                  states[at] === 'done' &&
                  key && (
                    <Button variant="link" onClick={() => give(key)}>
                      {part.fields.length > 1 ? 'Change it' : `${given(extension, key) ? 'Replace' : 'Give'} the ${labelOf(key)}`}
                    </Button>
                  )
                }
              >
                <p>
                  <Words text={part.text} />
                </p>
                {part.link && target && (
                  <div className="setup-link">
                    <a className="primary" href={target.href} target="_blank" rel="noopener noreferrer">
                      {part.link.label}
                      <ArrowSquareOutIcon aria-hidden />
                    </a>
                    <small>Opens {target.host} in a new tab.</small>
                  </div>
                )}
                {part.fields.map(field)}
                {saveError && unsent.length > 0 && failedAt === at && (
                  <Failed retry={() => void unsent.reduce<Promise<unknown>>((before, one) => before.then(() => save(one, typed(one))), Promise.resolve())}>
                    <b>Polvo did not save the {unsent.map(labelOf).join(' and the ')}.</b> {saveError}
                  </Failed>
                )}
                {part.help && !part.address_check && (
                  <Fold title={part.help.title ?? 'It does not work'}>
                    <Words text={part.help.text} />
                    {content && <Copy text={content} label="Copy the text" />}
                  </Fold>
                )}
                {redo && part.fields.includes(redo) && !missingOf(extension, [part]).length && (
                  <div>
                    <Button variant="link" onClick={() => setRedo(undefined)}>
                      {given(extension, redo) ? 'Keep the saved one' : 'Leave it empty'}
                    </Button>
                  </div>
                )}
                {part.address_check && address && <Copy text={address} label="Copy the address" />}
                {part.address_check && !missingOf(extension, [part]).length && !redo && waiting(part)}
              </Part>
            )
          })}
        </ol>
        {!!secret && !secret.set && needsAddress(setup) && !connected && reachable(extension) && (
          <p className="setup-other">
            <Button
              variant="link"
              onClick={() => {
                setPostOnly(!postOnly)
                setRedo(undefined)
              }}
            >
              {postOnly ? `Agents should also answer messages from ${title}` : `Agents should only post to ${title}, and answer nobody`}
            </Button>
          </p>
        )}
        {extension.state === 'in_setup' && begun(extension) && (
          <p className="setup-other">
            <Button variant="link" onClick={() => setStartingOver(true)}>
              Start over
            </Button>
          </p>
        )}
        <Bar
          close={way.close}
          error={failure}
          hint={
            missing.length ? undefined : !network ? 'Turn the network on first.' : unchecked ? `${title} has not checked the address yet.` : undefined
          }
        >
          <Button variant="primary" disabled={busy || !!saving || !!missing.length || !network} onClick={() => void go(last)}>
            {last ? 'Done' : 'Continue'}
          </Button>
        </Bar>
      </Frame>
      {question}
    </>
  )
}
