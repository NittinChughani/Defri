import { defineConfig } from "@playwright/test";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Chromium's default fake device beeps forever at 500 ms intervals. Simulate
// two groups of syllables, an internal pause and a genuine end of utterance.
if (!process.env.DEFRI_MIC_WAV) {
  const path = join(mkdtempSync(join(tmpdir(), "defri-test-")), "input.wav");
  const bytes = Buffer.alloc(44 + 3 * 32000);
  bytes.write("RIFF");
  bytes.writeUInt32LE(bytes.length - 8, 4);
  bytes.write("WAVEfmt ", 8);
  bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(1, 20);
  bytes.writeUInt16LE(1, 22);
  bytes.writeUInt32LE(16000, 24);
  bytes.writeUInt32LE(32000, 28);
  bytes.writeUInt16LE(2, 32);
  bytes.writeUInt16LE(16, 34);
  bytes.write("data", 36);
  bytes.writeUInt32LE(bytes.length - 44, 40);
  for (let i = 0; i < 48000; i++) {
    const t = i / 16000;
    if ((t > 0.12 && t < 0.52) || (t > 0.97 && t < 1.36))
      bytes.writeInt16LE(
        Math.round(6800 * Math.sin(2 * Math.PI * (230 * t + 120 * t * t))),
        44 + i * 2,
      );
  }
  writeFileSync(path, bytes);
  process.env.DEFRI_MIC_WAV = path;
}
export default defineConfig({
  testDir: "tests",
  workers: 1,
  use: {
    baseURL: "http://127.0.0.1:1420",
    viewport: { width: 1100, height: 760 },
    launchOptions: {
      args: [
        "--use-fake-device-for-media-stream",
        "--use-fake-ui-for-media-stream",
        "--use-file-for-fake-audio-capture=" + process.env.DEFRI_MIC_WAV,
      ],
      executablePath: process.env.PW_CHROMIUM,
    },
  },
  webServer: {
    command: "npm run dev",
    url: "http://127.0.0.1:1420",
    reuseExistingServer: !process.env.CI,
  },
});
