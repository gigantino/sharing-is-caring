FROM docker.io/library/rust:1.96-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock spelter.rs ./
COPY links/ links/
COPY src/ src/
COPY assets/ assets/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --locked --release && cp target/release/sharing-is-caring /server

FROM docker.io/library/debian:bookworm-slim
COPY --from=build /server /usr/local/bin/sharing-is-caring
USER 65532:65532
ENV BIND=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/sharing-is-caring"]
