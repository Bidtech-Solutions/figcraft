// Playwright settings for the Bidtech end-to-end tests. run.sh starts them in Playwright's image on
// the local Traefik network; TRAEFIK_IP is where figcraft.localhost is served.
import { defineConfig } from "@playwright/test";

const traefik = process.env.TRAEFIK_IP ?? "127.0.0.1";

export default defineConfig({
  testDir: "./tests",
  // The tests share one portal and build on each other's files: one at a time, in order.
  workers: 1,
  fullyParallel: false,
  timeout: 180_000,
  expect: { timeout: 60_000 },
  reporter: [["list"]],
  outputDir: "./results",
  use: {
    baseURL: "https://figcraft.localhost",
    // The local Traefik's certificate is its own.
    ignoreHTTPSErrors: true,
    locale: "en-US",
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    launchOptions: {
      args: [
        `--host-resolver-rules=MAP figcraft.localhost ${traefik}`,
        // No GPU in the container: WebGL through SwiftShader (the page is opened with ?webgl).
        "--use-angle=swiftshader",
        "--enable-unsafe-swiftshader",
        "--ignore-gpu-blocklist",
      ],
    },
  },
});
