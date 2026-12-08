// Build a signed release and gather everything to upload to GitHub in release/.
//
//   npm run release -- "Short notes shown in the update offer"
//
// Produces, for version X from src-tauri/tauri.conf.json:
//   release/ConcoraKey_X_x64-setup.exe   the installer (what installed apps update from)
//   release/ConcoraKey-setup.exe         the same file under a fixed name, for the website:
//                                        .../releases/latest/download/ConcoraKey-setup.exe
//   release/latest.json                  what installed apps check for updates
//
// Signing uses the private key at %USERPROFILE%\.tauri\concorakey.key, or the
// TAURI_SIGNING_PRIVATE_KEY environment variable if set. Without the key that matches
// the public key in tauri.conf.json, installed apps will refuse the update.

import { execSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const REPO = "johnk-svg/ConcoraKey";
const root = join(import.meta.dirname, "..");
const version = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8")).version;
const notes = process.argv[2] || `ConcoraKey ${version}`;

const keyPath = join(homedir(), ".tauri", "concorakey.key");
const env = { ...process.env };
if (!env.TAURI_SIGNING_PRIVATE_KEY) {
  if (!existsSync(keyPath)) {
    console.error(`No signing key: set TAURI_SIGNING_PRIVATE_KEY or put the key at ${keyPath}`);
    process.exit(1);
  }
  env.TAURI_SIGNING_PRIVATE_KEY = keyPath;
}
env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ??= "";

execSync("npx tauri build", { cwd: root, env, stdio: "inherit" });

const installer = `ConcoraKey_${version}_x64-setup.exe`;
// CARGO_TARGET_DIR lets a release build somewhere else, e.g. while a dev copy is running.
const target = process.env.CARGO_TARGET_DIR || join(root, "src-tauri", "target");
const built = join(target, "release", "bundle", "nsis", installer);
const signature = readFileSync(`${built}.sig`, "utf8").trim();

const out = join(root, "release");
rmSync(out, { recursive: true, force: true });
mkdirSync(out);
copyFileSync(built, join(out, installer));
copyFileSync(built, join(out, "ConcoraKey-setup.exe"));
writeFileSync(
  join(out, "latest.json"),
  JSON.stringify(
    {
      version,
      notes,
      pub_date: new Date().toISOString(),
      platforms: {
        "windows-x86_64": {
          signature,
          url: `https://github.com/${REPO}/releases/download/v${version}/${installer}`,
        },
      },
    },
    null,
    2
  ) + "\n"
);

console.log(`
Release ${version} is ready in release/. On GitHub:
  1. Create a release with tag v${version} (mark it as the latest release).
  2. Upload all three files from release/:
       ${installer}
       ConcoraKey-setup.exe
       latest.json
Installed copies find the update within 12 hours, or when ConcoraKey next starts.`);
