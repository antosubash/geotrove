# Build from the repository root: docker build -f services/convert/Dockerfile .
FROM rust:1.100-slim-trixie AS build
# `dev` builds much faster and runs slower. CI uses it.
ARG PROFILE=release
WORKDIR /src
COPY . .
# Locked: the images are built at the same time, and cargo cannot guard a cache that two builds share.
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target \
    cargo build --profile $PROFILE --locked -p geotrove-convert && \
    cp target/$([ $PROFILE = dev ] && echo debug || echo $PROFILE)/geotrove-convert /geotrove-convert

FROM rust:1.100-slim-trixie AS tippecanoe
RUN cargo install tippecanoe-rs --version =2.83.1 --locked --bin tippecanoe --root /usr/local

# The models that find faces and number plates. This downloads about 1.5 GB, and is only done again if `models` changes.
FROM python:3.13-slim-trixie AS export
COPY services/convert/models /models
RUN pip install --no-cache-dir -r /models/requirements.txt && python /models/export.py /output && rm -r ~/.cache

# Apart from the export, so that CI can put files that it kept in the place of this stage.
FROM scratch AS models
COPY --from=export /output /

FROM ubuntu:26.04
RUN apt-get update && apt-get install -y --no-install-recommends bubblewrap gdal-bin && rm -rf /var/lib/apt/lists/*
RUN useradd --uid 10001 --no-create-home geotrove && install -d -o geotrove -g geotrove /scratch
# Links a published image to the code, and carries the licence with it.
LABEL org.opencontainers.image.source=https://github.com/antosubash/geotrove org.opencontainers.image.licenses=Apache-2.0 \
    org.opencontainers.image.title="Geotrove converter" org.opencontainers.image.description="Converts files uploaded to Geotrove"
COPY LICENSE /usr/share/doc/geotrove/LICENSE
COPY --from=tippecanoe /usr/local/bin/tippecanoe /usr/local/bin/tippecanoe
COPY --from=models / /usr/share/geotrove/models
COPY --from=build /geotrove-convert /usr/local/bin/geotrove-convert
USER geotrove
CMD ["geotrove-convert"]
