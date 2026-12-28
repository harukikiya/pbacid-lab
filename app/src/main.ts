// 入口。ここから読むと全体が分かる。
//
//   core.ts          Rustの計算（WASM）を呼ぶ
//   gpu.ts           WebGPUの準備
//   volume/view.ts   見方1: 電池の中をのぞく
//   fleet/view.ts    見方2: 始動できる境目の地図（何日目の朝）
//   winters/view.ts  見方2のもう1枚: 季節と劣化を入れた地図（何年目の冬）
//   estimate/view.ts 見方3: 残量を当てる
//
// 流れは start を上から読めばよい。
//   GPUを開く → 見方を用意する → 見ているほうの frame を、画面の書きかえのたびに呼ぶ

import "./style.css"; // Viteでは、CSSも import でつなぐ
import { startCheck } from "./check";
import { Core } from "./core";
import { startEstimateView } from "./estimate/view";
import { startFleetView } from "./fleet/view";
import { openGpu } from "./gpu";
import { $, choice } from "./ui";
import { startVolumeView } from "./volume/view";
import { startWintersView } from "./winters/view";

/** 見方が持つ関数。frame は毎コマ、recolor は表示モードが変わったときに呼ぶ。 */
type View = { frame(now: number): void; recolor(): void };

/** WebGPUが使えなければ null を返し、理由をバッジに出す。 */
async function prepareGpu() {
  try {
    const device = await openGpu();
    // 計算の途中で起きた失敗は例外にならないので、ここで受けて画面に出す
    device.onuncapturederror = (e) => fail(`GPUの処理に失敗しました: ${e.error.message}`);
    void device.lost.then((info) => fail(`GPUが止まりました。ページを開き直してください（${info.message}）`));
    $("badge").textContent = "計算も描画もWebGPU";
    return device;
  } catch (e) {
    $("badge").textContent = "WebGPUなし: 計算はRust（CPU）、絵は平面で代用";
    $("no-gpu").textContent = `${(e as Error).message}。iPhoneではiOS 26以降が必要です。`;
    $("no-gpu").hidden = false;
    for (const b of document.querySelectorAll<HTMLButtonElement>("[data-needs-gpu]")) b.disabled = true;
    return null;
  }
}

/** 失敗をページの上のほうに出す。スマホでは開発者向けの画面を見られないため。 */
function fail(message: string) {
  $("error").textContent = message;
  $("error").hidden = false;
}

/** 表示モード。ページの外から data-theme を変えられたときも、GPUの絵の色をそろえる。 */
function watchTheme(views: View[]) {
  const root = document.documentElement;
  choice("theme", (value) => {
    if (value === "auto") delete root.dataset.theme;
    else root.dataset.theme = value;
  })("auto");
  // 変わったことを知る道は2つ: このページのボタン（data-theme）と、端末の設定
  const recolor = () => views.forEach((v) => v.recolor());
  new MutationObserver(recolor).observe(root, { attributeFilter: ["data-theme"] });
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", recolor);
}

/** 見方2の2枚の地図。上のボタンで切りかえ、見えているほうだけを動かす。 */
async function startMaps(device: GPUDevice | null): Promise<View> {
  const maps: Record<string, View> = {
    days: await startFleetView(await Core.create(), device),
    years: await startWintersView(await Core.create(), device),
  };
  let shown = "days";
  const open = (name: string) => {
    shown = name;
    for (const id of Object.keys(maps)) $(`map-${id}`).hidden = id !== name;
  };
  choice("map-kind", open)(shown);
  open(shown);
  return {
    frame: (now) => maps[shown].frame(now),
    recolor: () => Object.values(maps).forEach((m) => m.recolor()),
  };
}

async function start() {
  const device = await prepareGpu();
  // 3つの見方の計算が同じメモリを取り合わないよう、計算係は1人ずつ
  const views: Record<string, View> = {
    inside: await startVolumeView(await Core.create(), device),
    map: await startMaps(device),
    estimate: await startEstimateView(await Core.create(), device),
  };
  watchTheme(Object.values(views));
  startCheck(device);

  // 見方の切りかえ。知らない名前なら最初の見方を開く。
  // hidden を付けたほうは表示されず、下の loop でも動かさない
  const open = (name: string) => {
    const shown = name in views ? name : "inside";
    for (const id of Object.keys(views)) $(id).hidden = id !== shown;
    markTab(shown);
    return shown;
  };
  const markTab = choice("tabs", (value) => {
    current = open(value);
    location.hash = value; // 見方ごとに住所を持たせる
  });
  let current = open(location.hash.slice(1));
  addEventListener("hashchange", () => { current = open(location.hash.slice(1)); });

  // requestAnimationFrame は、次に画面を書きかえる直前に1回だけ関数を呼ぶ。
  // だから loop の中で次の分を頼み直す。別のタブを見ているあいだは呼ばれず、計算も止まる
  requestAnimationFrame(function loop(now) {
    views[current].frame(now); // 見えているほうだけ動かす
    requestAnimationFrame(loop);
  });
}

start().catch((e: Error) => fail(`始められませんでした: ${e.message}`));
