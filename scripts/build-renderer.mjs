#!/usr/bin/env node
/**
 * 生成 Tauri 用的渲染页 renderer/index.html。
 *
 *   node scripts/build-renderer.mjs
 *
 * UI 的唯一真源是 src/widget.js；这里补上桌面形态特有的三件事：
 *   1. 页面透明、没有页面级说明卡 —— 窗口就是组件本身；
 *   2. 量出组件的真实尺寸回报主进程；
 *   3. 把计时状态送到托盘提示与系统通知。
 */

import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DSH_TOKENS_CSS } from '../src/tokens.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = dirname(HERE);

const pluginSource = await readFile(join(ROOT, 'src', 'widget.js'), 'utf8');

try {
  new Function(pluginSource);
} catch (error) {
  console.error(`src/widget.js 语法错误：${error.message}`);
  process.exit(1);
}

async function vendor(pkg, file) {
  const target = join(ROOT, 'node_modules', pkg, 'umd', file);
  try {
    return await readFile(target, 'utf8');
  } catch {
    console.error('缺少 ' + target + ' —— 先跑一次 npm install');
    process.exit(1);
  }
}

const react = await vendor('react', 'react.production.min.js');
const reactDom = await vendor('react-dom', 'react-dom.production.min.js');

const SHELL = `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="color-scheme" content="light dark">
<title>番茄钟</title>
<style>
/*__TOKENS__*/

html,body{margin:0;padding:0;height:100%;overflow:hidden;background:transparent;font-family:"Segoe UI","PingFang SC","Hiragino Sans GB","Microsoft YaHei",system-ui,-apple-system,sans-serif;}
.dshp-root{right:13px !important;bottom:13px !important;}
.dshp-head,.dshp-pill{cursor:grab;}
.dshp-head:active,.dshp-pill:active{cursor:grabbing;}
.dshp-pill-hint{cursor:pointer;padding:5px;margin:-5px;border-radius:6px;transition:background .14s ease,color .14s ease;}
.dshp-pill-hint:hover{background:var(--dsw-alias-bg-layer-2);color:var(--dsw-alias-label-primary);}
@keyframes dshp-attention{0%{box-shadow:0 0 0 0 var(--dsw-alias-state-business-primary);}100%{box-shadow:0 0 0 16px transparent;}}
.dshp-root.dshp-attention .dshp-card,.dshp-root.dshp-attention .dshp-pill{animation:dshp-attention .7s ease-out 3;}
</style>
</head>
<body>
<div id="pomodoro-host"></div>
<script>/* React 18.3.1 UMD · MIT License */
/*__REACT__*/
</script>
<script>/* ReactDOM 18.3.1 UMD · MIT License */
/*__REACT_DOM__*/
</script>
<script>
(function () {
  "use strict";

  var tauri = window.__TAURI__ || null;
  var invoke = tauri && tauri.core && typeof tauri.core.invoke === "function" ? tauri.core.invoke.bind(tauri.core) : null;
  var shell = {
    platform: "tauri",
    reportSize: function (width, height) { if (invoke) invoke("report_size", { width: width, height: height }).catch(function () {}); },
    setTooltip: function (text) { if (invoke) invoke("set_tooltip", { text: text }).catch(function () {}); },
    notify: function (body) { if (invoke) invoke("notify", { body: body }).catch(function () {}); },
    startDrag: function () { if (invoke) invoke("start_drag").catch(function () {}); }
  };
  window.pomodoroShell = shell;
  var host = document.getElementById("pomodoro-host");

  var plugin = (function () {
    var module = { exports: {} };
    var exports = module.exports;
    var require = function (id) {
      if (id === "react") return window.React;
      throw new Error('[tauri] unexpected require("' + id + '")');
    };
/*__PLUGIN__*/
    return module.exports;
  })();

  var Widget = null;
  var ctx = {
    effect: function (fn) { var dispose = fn(); return typeof dispose === "function" ? dispose : function () {}; },
    slots: {
      inject: function (name, callback) { return callback(); },
      register: function (options, Component) { Widget = Component; return function () {}; }
    }
  };
  plugin.apply(ctx);
  window.ReactDOM.createRoot(host).render(window.React.createElement(Widget));

  var EXTRA = 26;
  function measure() {
    var root = document.querySelector(".dshp-root");
    if (!root) return;
    var rect = root.getBoundingClientRect();
    if (rect.width < 1 || rect.height < 1) return;
    shell.reportSize(Math.ceil(rect.width) + EXTRA, Math.ceil(rect.height) + EXTRA);
  }
  (function watchRoot() {
    var root = document.querySelector(".dshp-root");
    if (!root) { window.requestAnimationFrame(watchRoot); return; }
    if (window.ResizeObserver) new window.ResizeObserver(measure).observe(root);
    else setInterval(measure, 500);
    window.addEventListener("resize", measure);
    measure();
  })();

  (function enablePillExpand() {
    var widgetStore = plugin.store;
    if (!widgetStore) return;
    function attention() {
      var root = document.querySelector(".dshp-root");
      if (!root) return;
      root.classList.remove("dshp-attention");
      void root.offsetWidth;
      root.classList.add("dshp-attention");
      window.setTimeout(function () { root.classList.remove("dshp-attention"); }, 2200);
    }
    document.addEventListener("click", function (event) {
      var target = event.target;
      if (!target || !target.closest) return;
      if (target.closest(".dshp-pill-hint")) {
        event.stopPropagation();
        event.preventDefault();
        widgetStore.setOpen(true);
        return;
      }
      if (target.closest(".dshp-pill")) {
        event.stopPropagation();
        event.preventDefault();
      }
    }, true);
    window.__pomodoroReveal = function () {
      try { widgetStore.setOpen(true); attention(); return true; } catch (error) { return false; }
    };
    if (tauri && tauri.event && typeof tauri.event.listen === "function") {
      tauri.event.listen("reveal", function () { window.__pomodoroReveal(); }).catch(function () {});
    }
  })();

  var store = plugin.store;
  if (!store || !shell) return;
  var ZH = String(document.documentElement.lang || navigator.language || "zh").toLowerCase().indexOf("zh") === 0;
  var PHASE = ZH ? { focus: "专注", short: "短休息", long: "长休息" } : { focus: "Focus", short: "Break", long: "Long break" };
  function clock(ms) {
    var total = Math.max(0, Math.ceil(ms / 1000));
    var mm = Math.floor(total / 60);
    var ss = total % 60;
    return (mm < 10 ? "0" : "") + mm + ":" + (ss < 10 ? "0" : "") + ss;
  }
  var lastTooltip = "";
  var lastPulse = store.get().pulse;
  store.subscribe(function () {
    var state = store.get();
    var text = (PHASE[state.phase] || state.phase) + " " + clock(state.remaining);
    if (state.status === "paused") text += ZH ? " · 已暂停" : " · paused";
    else if (state.status === "idle") text += ZH ? " · 未开始" : " · ready";
    if (text !== lastTooltip) { lastTooltip = text; shell.setTooltip("番茄钟 · " + text); }
    if (state.pulse !== lastPulse) { lastPulse = state.pulse; if (state.toast) shell.notify(state.toast); }
  });
  var initial = store.get();
  shell.setTooltip("番茄钟 · " + (PHASE[initial.phase] || initial.phase) + " " + clock(initial.remaining));
})();
</script>
</body>
</html>`;

const html = SHELL
  .replace('/*__TOKENS__*/', () => DSH_TOKENS_CSS)
  .replace('/*__REACT__*/', () => react)
  .replace('/*__REACT_DOM__*/', () => reactDom)
  .replace('/*__PLUGIN__*/', () => pluginSource);

await mkdir(join(ROOT, 'renderer'), { recursive: true });
const out = join(ROOT, 'renderer', 'index.html');

/*
 * 构建期防线：把最后一段内联脚本原样解析一遍。
 * 这个页面是「外壳脚本 + 插件正文」拼出来的，两边一旦有同名声明
 * （例如都叫 store），浏览器只会抛一个 SyntaxError 让整页变成空白透明窗口 ——
 * 打包、启动全都正常，肉眼完全看不出问题。new Function 解析时就会报错，
 * 于是构建直接失败，而不是把白屏发出去。
 */
try {
  const open = html.lastIndexOf('<script>');
  const close = html.lastIndexOf('</script>');
  new Function(html.slice(open + '<script>'.length, close));
} catch (error) {
  console.error('renderer/index.html 内联脚本语法错误：' + error.message);
  process.exit(1);
}

await writeFile(out, html, 'utf8');

if (!html.includes('pomodoroShell')) {
  console.error('产物自检失败：缺少桌面侧装配代码');
  process.exit(1);
}

console.log(`[desktop] renderer/index.html  ${(html.length / 1024).toFixed(1)} KB`);
