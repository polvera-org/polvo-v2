import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:4141',
        changeOrigin: true,
        timeout: 0,
        proxyTimeout: 0,
        configure: (proxy) => {
          const emitter = proxy as unknown as {
            on: (
              event: 'proxyRes',
              listener: (
                proxyRes: { headers: Record<string, string | string[] | undefined> },
                req: unknown,
                res: { flushHeaders: () => void },
              ) => void,
            ) => void
          }
          emitter.on('proxyRes', (proxyRes, _req, res) => {
            const contentType = proxyRes.headers['content-type']
            if (typeof contentType === 'string' && contentType.includes('text/event-stream')) {
              proxyRes.headers['cache-control'] = 'no-cache'
              proxyRes.headers['x-accel-buffering'] = 'no'
              // Without this the page hears that the stream is open only at its first event.
              setTimeout(() => res.flushHeaders())
            }
          })
        },
      },
    },
  },
})
