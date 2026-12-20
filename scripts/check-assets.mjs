#!/usr/bin/env node
/** 构建前检查 Tauri 所需图标资源。 */
import { existsSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, "..");
const REQUIRED = [
  ["src-tauri/icons/icon.ico", "Windows 应用图标"],
  ["src-tauri/icons/icon.png", "应用 PNG 图标"],
  ["src-tauri/icons/tray.png", "托盘图标"],
];
let failed = 0;
for (const [relative, description] of REQUIRED) {
  const absolute = join(ROOT, relative);
  const ok = existsSync(absolute) && statSync(absolute).size > 0;
  console.log(`${ok ? "  ok  " : " FAIL "} ${relative} — ${description}`);
  if (!ok) failed += 1;
}
if (failed > 0) { console.error("\n图标缺失。先跑：npm run icons（需要 Python + Pillow）"); process.exit(1); }
console.log("图标资源就绪。");