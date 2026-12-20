/**
 * Tauri 桌面外壳的真实浏览器 DOM 测试。
 *
 * 通过 mock window.__TAURI__ 捕获 shell 发出的 invoke / event.listen，
 * 验证：组件挂载、尺寸上报、托盘提示、原生拖动调用、胶囊展开规则、
 * 设置面板、二次启动唤醒钩子。
 */
import { spawn } from "node:child_process";
import { existsSync, rmSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const PKG = join(HERE, "..");
const WORK = join(PKG, ".dom-test");
const BROWSERS = [
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe",
];
const browser = BROWSERS.find((candidate) => existsSync(candidate));
if (!browser) { console.error("没有找到 Chrome / Edge，跳过 Tauri 外壳 DOM 测试。"); process.exit(0); }

const renderer = await readFile(join(PKG, "renderer", "index.html"), "utf8");
const react = await readFile(join(PKG, "node_modules", "react", "umd", "react.production.min.js"), "utf8");
const reactDom = await readFile(join(PKG, "node_modules", "react-dom", "umd", "react-dom.production.min.js"), "utf8");
const open = renderer.lastIndexOf("<script>");
const close = renderer.lastIndexOf("</script>");
const shellScript = renderer.slice(open + "<script>".length, close);
const styleOpen = renderer.indexOf("<style>");
const styleClose = renderer.indexOf("</style>");
const rendererCss = renderer.slice(styleOpen + "<style>".length, styleClose);

const PRELUDE = `
window.__probe = { calls: [], listeners: {} };
window.__TAURI__ = {
  core: {
    invoke: function (cmd, args) {
      window.__probe.calls.push({ cmd: cmd, args: args || {} });
      return Promise.resolve(null);
    }
  },
  event: {
    listen: function (name, cb) {
      window.__probe.listeners[name] = cb;
      return Promise.resolve(function () {});
    }
  }
};
`;

const DRIVER = `
(function () {
  var results = [];
  function ok(cond, label) { results.push((cond ? "PASS" : "FAIL") + "|" + label); }
  function settle() { return new Promise(function (r) { setTimeout(r, 0); }); }
  function calls(cmd) { return window.__probe.calls.filter(function (c) { return c.cmd === cmd; }); }
  function finish() {
    document.getElementById("result").textContent = results.join("\\n");
    document.title = results.every(function (r) { return r.indexOf("PASS") === 0; }) ? "TAURI-DOM-OK" : "TAURI-DOM-FAIL";
  }
  (async function run() {
    await settle(); await settle(); await settle();
    ok(!!document.querySelector(".dshp-root"), "Tauri 外壳挂载出组件");
    ok(window.pomodoroShell && window.pomodoroShell.platform === "tauri", "pomodoroShell 标记为 tauri 平台");
    ok(window.pomodoroShell && typeof window.pomodoroShell.startDrag === "function", "暴露 startDrag 原生拖动接口");
    ok(calls("report_size").length > 0, "组件把自身尺寸回报给 Rust 后端");
    ok(calls("set_tooltip").some(function (c) { return String(c.args.text || "").indexOf("番茄钟") === 0; }), "托盘提示已发送");
    ok(typeof window.__probe.listeners.reveal === "function", "已监听 Rust 的 reveal 唤醒事件");
    ok(!!document.querySelector(".dshp-card"), "默认展开态渲染出卡片");
    var icons = document.querySelectorAll(".dshp-icon-btn");
    icons[0].click();
    await settle();
    ok(!!document.querySelector(".dshp-more"), "点设置按钮能展开设置面板");
    icons[0].click();
    await settle();
    ok(!document.querySelector(".dshp-more"), "再次点设置按钮收起设置面板");
    var head = document.querySelector(".dshp-head");
    var beforeDrag = calls("start_drag").length;
    head.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, pointerType: "mouse", button: 0 }));
    await settle();
    ok(calls("start_drag").length === beforeDrag + 1, "标题栏空白处触发 Rust 原生拖动");
    var beforeButton = calls("start_drag").length;
    icons[0].dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, pointerType: "mouse", button: 0 }));
    await settle();
    ok(calls("start_drag").length === beforeButton, "标题栏按钮不会误触发拖动");
    icons[icons.length - 1].click();
    await settle();
    var pill = document.querySelector(".dshp-pill");
    ok(!!pill && !document.querySelector(".dshp-card"), "收起成胶囊");
    if (pill) {
      var beforePillDrag = calls("start_drag").length;
      pill.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true, pointerType: "mouse", button: 0 }));
      await settle();
      ok(calls("start_drag").length === beforePillDrag + 1, "胶囊主体触发 Rust 原生拖动");
      pill.click();
      await settle();
      ok(!document.querySelector(".dshp-card"), "点胶囊主体不会误展开（保持原桌面版行为）");
      var hint = document.querySelector(".dshp-pill-hint");
      ok(!!hint, "胶囊存在展开箭头");
      hint.click();
      await settle(); await settle();
      ok(!!document.querySelector(".dshp-card"), "点胶囊箭头能展开");
    }
    var icons2 = document.querySelectorAll(".dshp-icon-btn");
    icons2[icons2.length - 1].click();
    await settle();
    ok(!!document.querySelector(".dshp-pill"), "再次收起为胶囊");
    var revealed = window.__pomodoroReveal();
    await settle();
    ok(revealed === true, "唤醒钩子返回 true");
    ok(!!document.querySelector(".dshp-card"), "唤醒后自动展开成卡片");
    var root = document.querySelector(".dshp-root");
    ok(!!root && root.classList.contains("dshp-attention"), "唤醒时带高亮动画类");
    icons2 = document.querySelectorAll(".dshp-icon-btn");
    icons2[icons2.length - 1].click();
    await settle();
    window.__probe.listeners.reveal({});
    await settle();
    ok(!!document.querySelector(".dshp-card"), "收到 Rust reveal 事件后自动展开");
    finish();
  })().catch(function (error) {
    results.push("FAIL|测试脚本抛异常：" + (error && error.message ? error.message : String(error)));
    finish();
  });
})();
`;

const html = [
  "<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>tauri-dom-test</title><style>",
  rendererCss,
  "</style></head><body><div id=\"pomodoro-host\"></div><pre id=\"result\">pending</pre>",
  "<script>", react, "</script>",
  "<script>", reactDom, "</script>",
  "<script>", PRELUDE, "</script>",
  "<script>", shellScript, "</script>",
  "<script>", DRIVER, "</script>",
  "</body></html>",
].join("\n");

await mkdir(WORK, { recursive: true });
const page = join(WORK, "tauri-dom-test.html");
await writeFile(page, html, "utf8");
const profile = join(WORK, "profile-tauri");
rmSync(profile, { recursive: true, force: true });
const dom = await new Promise((resolve) => {
  const child = spawn(browser, [
    "--headless=new", "--disable-gpu", "--no-first-run", "--no-default-browser-check",
    "--disable-extensions", "--virtual-time-budget=15000",
    "--user-data-dir=" + profile, "--dump-dom", pathToFileURL(page).href,
  ], { stdio: ["ignore", "pipe", "ignore"] });
  let out = "";
  child.stdout.on("data", (chunk) => { out += chunk; });
  child.on("exit", () => resolve(out));
});
rmSync(profile, { recursive: true, force: true });

const unescapeHtml = (value) => value.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, "\"").replace(/&#39;/g, "'").replace(/&amp;/g, "&");
const match = dom.match(/<pre id="result">([\s\S]*?)<\/pre>/);
if (!match) { console.error("Tauri 外壳 DOM 测试失败：页面没有产出结果。"); process.exit(1); }
const lines = unescapeHtml(match[1]).split("\n").filter(Boolean);
if (lines.length === 0 || lines.some((line) => !line.includes("|"))) { console.error("Tauri 外壳 DOM 测试没有产出有效结果。"); process.exit(1); }
let failures = 0;
for (const line of lines) {
  const [status, label] = line.split("|");
  const pass = status === "PASS";
  if (!pass) failures += 1;
  console.log((pass ? "  ok   " : " FAIL  ") + label);
}
console.log("");
if (failures > 0) { console.error("Tauri 外壳 DOM 测试未通过：" + failures + " 项"); process.exit(1); }
console.log("Tauri 外壳 DOM 测试全部通过（" + lines.length + " 项，真实浏览器 + mock Tauri 后端）。");