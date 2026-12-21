# qmd for Polvo's wiki search, with its embedding model. Polvo builds it on demand
# from this file (`apps/server/src/wiki/qmd/mod.rs`); no other files are needed.
# The base image and the model are pinned by checksum. qmd pins its direct dependencies;
# npm resolves the rest at build time, as qmd ships no lockfile.
FROM node:22-bookworm-slim@sha256:c88745c2d38bc82ba20d2bdfdb18423b1d2b8968dbcfc6dbae140044ed14b31e

# Before qmd, so the build shows its steps in order: BuildKit downloads the model while it
# pulls Node.js, and installs qmd after both.
ADD --chmod=644 --checksum=sha256:b5ce9d77a3fc4b3b39ccb5643c36777911cc4eb46a66962eadfa3f5f60490d63 \
  https://huggingface.co/ggml-org/embeddinggemma-300M-GGUF/resolve/0f741b5a6585bd53aeb15cd1372c56f2a0f65e12/embeddinggemma-300M-Q8_0.gguf \
  /opt/embeddinggemma-300M-Q8_0.gguf
ENV QMD_EMBED_MODEL=/opt/embeddinggemma-300M-Q8_0.gguf

# qmd reads code with tree-sitter's WebAssembly grammars, so the native builds are skipped.
# better-sqlite3 then fetches its prebuilt binary.
RUN npm install -g --ignore-scripts --no-audit --no-fund @tobilu/qmd@2.9.0 \
 && cd /usr/local/lib/node_modules/@tobilu/qmd \
 && npm rebuild better-sqlite3 \
 && npm cache clean --force
