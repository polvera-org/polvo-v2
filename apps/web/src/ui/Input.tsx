import type { ComponentProps } from 'react'

/** `bare` leaves the box to the caller, for a field that sits inside a box of its own. */
type Bare = { bare?: boolean }

export function Input({ bare, className, ...props }: ComponentProps<'input'> & Bare) {
  return <input className={bare ? className : className ? `input ${className}` : 'input'} {...props} />
}

export function Textarea({ bare, className, ...props }: ComponentProps<'textarea'> & Bare) {
  return <textarea className={bare ? className : className ? `input ${className}` : 'input'} {...props} />
}
