FROM node:24-bookworm-slim AS build
WORKDIR /web
RUN npm install -g pnpm@12.30.1
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml .npmrc ./
COPY patches patches
RUN pnpm install --frozen-lockfile
COPY . .
# Building runs the page once, so it wants these, but keeps none of them.
RUN LIVEKIT_URL=- LIVEKIT_API_KEY=- LIVEKIT_API_SECRET=- pnpm build && CI=true pnpm prune --prod --ignore-scripts

FROM node:24-bookworm-slim
WORKDIR /web
COPY --from=build /web/build build
COPY --from=build /web/node_modules node_modules
COPY --from=build /web/package.json .
USER node
CMD ["node", "build"]
