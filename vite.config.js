import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
var host = process.env.TAURI_DEV_HOST;
export default defineConfig({
    plugins: [react()],
    clearScreen: false,
    envPrefix: ["VITE_", "TAURI_"],
    server: {
        port: 5173,
        strictPort: true,
        host: host || false,
    },
    build: {
        target: process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari15",
        outDir: "dist",
        minify: !process.env.TAURI_ENV_DEBUG ? "esbuild" : false,
        sourcemap: !!process.env.TAURI_ENV_DEBUG,
    },
    test: {
        environment: "node",
        include: ["src/**/*.test.ts"],
    },
});
