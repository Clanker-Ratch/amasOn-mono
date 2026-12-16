# Builds the Angular app and serves the static files with Caddy.
# Build context: web/. HTTPS is done by the edge Caddy (infra/deploy).

FROM node:24-alpine AS build
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM caddy:2.11-alpine
COPY Caddyfile /etc/caddy/Caddyfile
COPY --from=build /src/dist/amason-web/browser /srv
