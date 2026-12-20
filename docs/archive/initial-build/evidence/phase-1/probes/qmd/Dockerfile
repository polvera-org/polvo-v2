# Minimal derived probe image for @tobilu/qmd on Node.js (MIT) — NOT Bun (LGPL-2.0).
# Base image: sandcrab/base:0.1.0-arm64 (Debian 13 trixie, aarch64, glibc 2.41).
# Probe only; does not modify ../sandcrab.

FROM node:22-bookworm-slim AS qmd-builder

# Native build toolchain only in builder stage (needed by tree-sitter-javascript / node-gyp-build).
RUN apt-get update \
 && apt-get install -y --no-install-recommends python3 make g++ ca-certificates \
 && rm -rf /var/lib/apt/lists/*

# Install @tobilu/qmd globally. No model weights are downloaded at build time.
RUN npm install -g --no-audit --no-fund @tobilu/qmd@2.9.0 \
 && npm cache clean --force

FROM sandcrab/base:0.1.0-arm64

# Copy Node.js 22 LTS (MIT) runtime and built @tobilu/qmd package (no build toolchain, no npm cache).
COPY --from=qmd-builder /usr/local/bin/node /usr/local/bin/node
COPY --from=qmd-builder /usr/local/lib/node_modules/@tobilu/qmd /usr/local/lib/node_modules/@tobilu/qmd
RUN ln -s /usr/local/lib/node_modules/@tobilu/qmd/bin/qmd /usr/local/bin/qmd

CMD ["qmd", "--help"]
