FROM node:22-slim

WORKDIR /app

COPY package.json ./
RUN npm install --include=dev --no-audit --no-fund

COPY . .
RUN npm run build \
    && npm prune --omit=dev \
    && npm cache clean --force

ENV NODE_ENV=production

EXPOSE 3000

CMD ["node", "server/index.js"]
