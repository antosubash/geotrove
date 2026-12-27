# Build from the repository root: docker build -f services/convert/Dockerfile .
FROM rust:1.100-slim-trixie AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p geotrove-convert && cp target/release/geotrove-convert /geotrove-convert

FROM ubuntu:26.04
RUN apt-get update && apt-get install -y --no-install-recommends bubblewrap gdal-bin && rm -rf /var/lib/apt/lists/*
RUN useradd --uid 10001 --no-create-home geotrove && install -d -o geotrove -g geotrove /scratch
COPY --from=build /geotrove-convert /usr/local/bin/geotrove-convert
USER geotrove
CMD ["geotrove-convert"]
