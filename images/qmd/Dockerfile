# Product qmd image for Polvo wiki retrieval.
# Pins @tobilu/qmd 2.9.0 on Node.js 22 (MIT). Does not bundle Bun.
# Base: sandcrab/base:0.1.0-arm64. Build:
#   docker build -t polvo/qmd:2.9.0 images/qmd

FROM node:22-bookworm-slim AS qmd-builder

RUN apt-get update \
 && apt-get install -y --no-install-recommends python3 make g++ ca-certificates \
 && rm -rf /var/lib/apt/lists/*

RUN npm install -g --no-audit --no-fund @tobilu/qmd@2.9.0 \
 && npm cache clean --force

FROM sandcrab/base:0.1.0-arm64

COPY --from=qmd-builder /usr/local/bin/node /usr/local/bin/node
COPY --from=qmd-builder /usr/local/lib/node_modules/@tobilu/qmd /usr/local/lib/node_modules/@tobilu/qmd
RUN ln -s /usr/local/lib/node_modules/@tobilu/qmd/bin/qmd /usr/local/bin/qmd

CMD ["qmd", "--help"]
