# SPDX-License-Identifier: AGPL-3.0-or-later
#
# Optional container image; the release archives are the primary way to
# install (docs/DEPLOYMENT.md). Builds the frontend and a static musl binary,
# then runs it as an unprivileged user with its data in a volume:
#
#   docker build -t hywarp .
#   docker run -p 8080:8080 -v hywarp:/var/lib/hywarp hywarp
#
# The first start prints the setup wizard's access secret to the log.

FROM node:24-alpine AS frontend
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

FROM rust:1-alpine AS backend
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
COPY --from=frontend /src/frontend/dist frontend/dist
ENV HYWARP_REQUIRE_FRONTEND=1
RUN cargo build --release --locked -p hywarp

FROM alpine:3
RUN adduser -D -H -u 10001 hywarp \
    && mkdir -p /var/lib/hywarp \
    && chown hywarp:hywarp /var/lib/hywarp \
    && chmod 0700 /var/lib/hywarp
COPY --from=backend /src/target/release/hywarp /usr/local/bin/hywarp
USER hywarp
# Real environment variables override .env, so these hold after setup too.
ENV HYWARP_HOME=/var/lib/hywarp BIND_HOST=0.0.0.0 PORT=8080
VOLUME /var/lib/hywarp
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s CMD wget -qO- http://127.0.0.1:8080/healthz || exit 1
ENTRYPOINT ["hywarp"]
CMD ["start"]
