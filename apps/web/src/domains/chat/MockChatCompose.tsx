import type { MockChatComposeProps } from './MockChatCompose.types'
import { MockChatComposeForm } from "./MockChatComposeForm"

export function MockChatCompose(props: MockChatComposeProps) {
  return <MockChatComposeForm {...props} />
}
