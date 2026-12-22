import { useEffect, useState } from 'react'
import { XIcon } from '@phosphor-icons/react'
import { listAvailableModels, mapUnknownError, type AvailableModel, type ProviderAccountInfo } from '../../api'
import { Button } from '../../ui/Button'
import { SearchSelect, type Choice } from '../../ui/SearchSelect'
import { labelForModel } from './modelCatalog'

/**
 * The models a connected API account offers in the model pickers. "Add a model" searches what the
 * provider lists for the key, and takes a typed id that it does not list.
 */
export function ModelsField({
  account,
  models,
  change,
}: {
  account: ProviderAccountInfo
  models: string[]
  change: (models: string[]) => void
}) {
  const [listed, setListed] = useState<AvailableModel[]>([])
  const [error, setError] = useState<string>()
  useEffect(() => {
    let live = true
    setError(undefined)
    listAvailableModels(account.id).then(
      (res) => live && setListed(res.models),
      (err) => live && setError(mapUnknownError(err).message),
    )
    return () => {
      live = false
    }
  }, [account.id])
  const options: Choice<string>[] = listed
    .filter((model) => !models.includes(model.id))
    .map((model) => ({
      value: model.id,
      label: model.name,
      hint: model.name === model.id ? undefined : model.id,
      keywords: model.id,
    }))
  return (
    <div className="stack">
      <strong>Models</strong>
      <ul className="model-list" aria-label="Models">
        {models.map((id) => (
          <li key={id}>
            <span>
              {labelForModel(id)}
              {labelForModel(id) !== id && <small>{id}</small>}
            </span>
            <Button
              variant="tool"
              title={models.length === 1 ? 'An account offers at least one model' : 'Remove'}
              aria-label={`Remove ${id}`}
              disabled={models.length === 1}
              onClick={() => change(models.filter((model) => model !== id))}
            >
              <XIcon size={14} />
            </Button>
          </li>
        ))}
      </ul>
      <SearchSelect
        label="Add a model"
        placeholder="Search or type a model id…"
        value=""
        options={options}
        change={(id) => change([...models, id])}
        typed={(query) =>
          models.includes(query) || options.some((option) => option.value === query)
            ? undefined
            : { value: query, label: `Add “${query}”` }
        }
      />
      <small>
        {error
          ? `The provider's list couldn't be loaded, so type a model id. ${error}`
          : 'The agents of this account can use these models.'}
      </small>
    </div>
  )
}
