declare const __POLVO_VERSION__: string

/** Polvo's version, read from the workspace's Cargo.toml when the site is built (vite.config.ts). */
export const VERSION: string = typeof __POLVO_VERSION__ === 'string' ? __POLVO_VERSION__ : ''
