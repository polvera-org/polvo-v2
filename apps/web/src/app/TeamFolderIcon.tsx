export function TeamFolderIcon({ size, weight }: { size: number; weight: string }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={weight === 'fill' ? 2.1 : 1.7}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M5 20H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l3 3h8a2 2 0 0 1 2 2v2" />
      <circle cx="13" cy="15" r="3" />
      <path d="M9 22a4 4 0 0 1 8 0m2-10a3.5 3.5 0 0 1 0 6 5 5 0 0 1 3 4" />
    </svg>
  )
}

