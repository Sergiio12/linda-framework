import { defineConfig } from "vite";
export default defineConfig({
  server: {
    host: "0.0.0.0",
    allowedHosts: [".e2b.app"],
    proxy: {
      "/api": "http://127.0.0.1:8082",
      "/actuator": "http://127.0.0.1:8082",
    },
  },
  preview: { host: "0.0.0.0", allowedHosts: [".e2b.app"] },
});
