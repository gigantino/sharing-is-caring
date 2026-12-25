FROM docker.io/library/debian:trixie-slim AS build
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates clang curl git lld python3
ARG BLOOD=0.0.23
WORKDIR /blood
RUN archive="blood-$BLOOD-linux-$(uname -m | sed s/aarch64/arm64/).tar.gz" \
    && curl -fsSL --remote-name-all "https://github.com/anomalyco/blood/releases/download/v$BLOOD/{$archive,SHA256SUMS.txt}" \
    && sha256sum --ignore-missing --strict -c SHA256SUMS.txt \
    && tar -xzf "$archive" \
    && rm "$archive"
ENV PATH="/blood:$PATH"
WORKDIR /app
COPY . .
RUN sh build.sh && blood build server.main --opt z --lto full -o build/server

FROM docker.io/library/debian:trixie-slim
COPY --from=build /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=build /app/assets /assets
COPY --from=build /app/build/server /usr/local/bin/sharing-is-caring
USER 65532:65532
ENV ASSETS=/assets BIND=0.0.0.0:8080 RES_OPTIONS="timeout:1 attempts:2"
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/sharing-is-caring"]
