#!/usr/bin/env node
/**
 * 一条命令跑完 Tauri 版构建 + 全部自动化测试。
 *
 *   node scripts/verify-all.mjs              构建渲染页 + 组件 DOM 测试 + Tauri 外壳 DOM 测试
 *   node scripts/verify-all.mjs --package    再加上 cargo tauri build（Rust 二进制 + NSIS 安装包）
 */
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = join(HERE, "..");
const argv = process.argv.slice(2);
const steps = [];
const node = process.execPath;

function step(label, command, args, options = {}) {
  process.stdout.write(`\n──────── ${label} ────────\n`);
  const result = spawnSync(command, args, { stdio: "inherit", cwd: ROOT, ...options });
  const ok = result.status === 0;
  steps.push({ label, ok });
  if (!ok) process.stdout.write(`  ↑ ${label} 失败（exit=${result.status}）\n`);
  return ok;
}
function nodeStep(label, script, args = []) {
  return step(label, node, [script, ...args]);
}

nodeStep("1. 检查图标资源", join(HERE, "check-assets.mjs"));
nodeStep("2. 构建 Tauri 渲染页（renderer/index.html）", join(ROOT, "scripts", "build-renderer.mjs"));
nodeStep("3. 真实浏览器 DOM 测试（组件本体）", join(HERE, "dom-test.mjs"));
nodeStep("4. 真实浏览器 DOM 测试（Tauri 外壳契约）", join(HERE, "dom-test-tauri.mjs"));

if (argv.includes("--package")) {
  step("5. 构建 Rust 版并打包（cargo tauri build）", "cargo", ["tauri", "build"]);
}

process.stdout.write("\n════════════════ 汇总 ════════════════\n");
let failed = 0;
for (const entry of steps) {
  process.stdout.write(`${entry.ok ? "  通过 " : "  失败 "} ${entry.label}\n`);
  if (!entry.ok) failed += 1;
}
process.stdout.write(`\n${steps.length - failed}/${steps.length} 步通过\n`);
process.exit(failed === 0 ? 0 : 1);