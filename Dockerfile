FROM rust:1-slim AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked

FROM debian:stable-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 clove && install -d -o clove /data
COPY --from=build /src/target/release/clove-search /usr/local/bin/
COPY seeds /usr/share/clove-search/seeds
USER clove
# The program looks for data/ in the folder where it runs.
WORKDIR /
VOLUME /data
EXPOSE 7700
ENV LISTEN=0.0.0.0:7700
ENTRYPOINT ["clove-search"]
CMD ["serve"]
