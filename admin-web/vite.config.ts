import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

const repo = fileURLToPath(new URL('..', import.meta.url));

// Fejlesztéskor a Vite a /api kéréseket a helyben futó szerverhez küldi tovább, így a felület
// és az API ugyanarról a címről jön (a SameSite=Strict süti és az eredet-ellenőrzés miatt).
const server = process.env.VELA_DEV_SERVER ?? 'http://127.0.0.1:8080';

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    // A design tokenek és a logók a repó design/ mappájából jönnek.
    fs: { allow: [repo] },
    proxy: { '/api': { target: server } },
  },
  build: {
    target: 'es2022',
    // A forrástérkép nem kerül a kiadott felületbe.
    sourcemap: false,
  },
  test: {
    environment: 'jsdom',
    globals: true,
    setupFiles: ['src/test/setup.ts'],
  },
});
