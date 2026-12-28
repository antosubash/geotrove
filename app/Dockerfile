# Build from the repository root: docker build -f app/Dockerfile .
FROM node:24-trixie-slim AS assets
WORKDIR /src/app
COPY app/package.json app/package-lock.json app/.npmrc ./
RUN npm ci
COPY app/ ./
RUN npm run build

FROM rust:1.100-slim-trixie AS build
# `dev` builds much faster and runs slower. CI uses it.
ARG PROFILE=release
WORKDIR /src
COPY . .
# Locked: the images are built at the same time, and cargo cannot guard a cache that two builds share.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target \
    cargo build --profile $PROFILE --locked -p geotrove && \
    cp target/$([ $PROFILE = dev ] && echo debug || echo $PROFILE)/geotrove-server /geotrove

FROM ubuntu:26.04
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
# The converter runs as the same user, so both can use the files in /scratch.
RUN useradd --uid 10001 --no-create-home geotrove && install -d -o geotrove -g geotrove /app/storage /scratch
# Links a published image to the code, and carries the licence with it.
LABEL org.opencontainers.image.source=https://github.com/antosubash/geotrove org.opencontainers.image.licenses=Apache-2.0 \
    org.opencontainers.image.title=Geotrove org.opencontainers.image.description="The Geotrove app and its workers"
COPY LICENSE /usr/share/doc/geotrove/LICENSE
WORKDIR /app
COPY --from=build /geotrove /usr/local/bin/geotrove
COPY app/resources/views resources/views
COPY app/lang lang
COPY app/public public
COPY --from=assets /src/app/public/build public/build
USER geotrove
ENV APP_BASE_PATH=/app SERVER_HOST=0.0.0.0 SERVER_PORT=8000
EXPOSE 8000
CMD ["geotrove", "serve"]
