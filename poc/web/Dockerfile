# The website: `docker build -f poc/web/Dockerfile .`, as it needs the crates of the whole repository.
FROM rust:1-slim-trixie AS build
COPY . /source
WORKDIR /source
RUN cargo build --release --locked -p ironfly-web

FROM debian:trixie-slim
COPY --from=build /source/target/release/ironfly-web /usr/local/bin/
USER nobody
ENV LISTEN=0.0.0.0:8080
# It ignores the usual signal, as the first process of a container, and there is nothing to finish.
STOPSIGNAL SIGKILL
ENTRYPOINT ["ironfly-web"]
