// 見方2のもう1枚「何年目の冬」: ボタンやつまみと、計算・描画をつなぐ。
//
// 作りは ../fleet/view.ts と同じ。条件が変わったときだけ全部を計算し直し、結果はGPUに
// 置いたまま描く。先にそちらを読むと早い。

import type { Core, Life } from "../core";
import { placeLabels } from "../fleet/labels";
import { drawMap, FleetRenderer, readMapColors } from "../fleet/renderer";
import { $, fitCanvas, slider } from "../ui";
import { marginChart } from "./chart";
import drawCode from "./draw.wgsl?raw";
import { DAYS, DAYS_PER_YEAR, DRIVE_MIN, WintersGpu, YEARS } from "./engine";

/** 年の境目の線と、付ける文字。「3年」の線より上なら、3年はもつ。 */
const LEVELS = Array.from({ length: YEARS }, (_, i): [number, string] =>
  [(i + 1) * DAYS_PER_YEAR, `${i + 1}年`]);

/** 何年目かを、色の濃さ（0〜1）に直す。draw.wgsl と同じ。 */
const shadeOf = (day: number) => Math.floor(day / DAYS_PER_YEAR) / YEARS;

/** 日数を「3年目の1月」に直す。4月に始める。Rustの winters::year_and_month と同じ。 */
function when(day: number) {
  const month = Math.floor(((day % DAYS_PER_YEAR) * 12) / DAYS_PER_YEAR);
  return `${Math.floor(day / DAYS_PER_YEAR) + 1}年目の${((3 + month) % 12) + 1}月`;
}

/** 「何年目の冬」を始める。返すのは、毎コマ呼ぶ関数と、色を読み直す関数。 */
export async function startWintersView(core: Core, device: GPUDevice | null) {
  const canvas = $<HTMLCanvasElement>("winters-canvas");
  // 10年ぶんなので、CPUだけのときは台数を減らす
  const size = device ? 512 : 128;
  const life: Life = { darkA: 0.03, crankA: 150, daysPerWeek: 5, snapC: 0, hardenDays: 90 };
  const picked = { x: 0.5, y: 25 / DRIVE_MIN.high }; // 選んでいる1台。東京、片道25分
  // 場所の名前は、index.html の横の目盛りから読む（同じ名前を2か所に書かない）
  const places = [...document.querySelectorAll("#winters-places span")].map((s) => s.textContent!);
  const renderer = device && await FleetRenderer.create(device, canvas, drawCode, DAYS);
  const gpu = device && await WintersGpu.create(device, size);
  if (renderer && gpu) renderer.show(gpu.failDay, size);
  core.newWinters(size, DRIVE_MIN.low, DRIVE_MIN.high);
  let onCpu: Uint32Array | null = null;
  let colors = readMapColors();
  let month = 0; // 始めてから何か月目の地図か
  let playing = false;
  let redraw = true;

  // ===== 計算 =====

  // 計算中に条件が変わったら、終わってから最新の条件でもう一度だけ計算する（fleet/view.ts と同じ）
  let running = false;
  let again = false;
  async function recalculate() {
    if (running) { again = true; return; }
    running = true;
    do {
      again = false;
      core.setLife(life);
      const start = performance.now();
      if (gpu) await gpu.run(core);
      else onCpu = core.runWinters().slice();
      const ms = Math.round(performance.now() - start);
      $("winters-ms").textContent = `${gpu ? "GPU" : "CPU"}で${ms}ミリ秒`;
      placeLabels($("winters-labels"), size, LEVELS, core.wintersFailDay);
      describe();
      redraw = true;
      await new Promise(requestAnimationFrame);
    } while (again);
    running = false;
  }

  /** 選んだ1台のようす。1台だけなので、いつもRust（CPU）で計算する。 */
  function describe() {
    const [x, y] = [picked.x, picked.y].map((v) => Math.round(v * (size - 1)));
    const day = core.wintersFailDay(x, y);
    const weeks = core.wintersHistory(x, y);
    const capacity = Math.round(weeks[weeks.length - 1].capacity * 100);
    const drive = Math.round(DRIVE_MIN.low + ((DRIVE_MIN.high - DRIVE_MIN.low) * y) / (size - 1));
    $("winters-pin").style.left = `${picked.x * 100}%`;
    $("winters-pin").style.bottom = `${picked.y * 100}%`;
    $("winters-title").textContent = `${placeName((x / (size - 1)) * (places.length - 1))}、片道${drive}分の1台`;
    $("winters-result").textContent = day >= DAYS
      ? `10年たっても始動できます。使える容量は、新品の${capacity}%です。`
      : `${when(day)}に始動できなくなります。使える容量は、新品の${capacity}%です。`;
    const box = $("winters-chart");
    box.innerHTML = marginChart(weeks, day < DAYS, Math.max(260, box.clientWidth));
  }

  /** 場所の番号を名前にする。2つの場所のあいだなら、両方の名前を出す。 */
  function placeName(place: number) {
    const near = Math.round(place);
    if (Math.abs(place - near) < 0.2) return places[near];
    return `${places[Math.floor(place)]}と${places[Math.ceil(place)]}のあいだ`;
  }

  // ===== 操作 =====

  const change = (part: Partial<Life>) => {
    Object.assign(life, part);
    void recalculate();
  };
  slider("winters-days", (v) => (v === 0 ? "乗らない" : `週${v}日`), (v) => change({ daysPerWeek: v }));
  slider("winters-snap", (v) => (v === 0 ? "平年どおり" : `平年より${v}℃低い`), (v) => change({ snapC: v }));
  slider("winters-harden", (v) => `${v}日`, (v) => change({ hardenDays: v }));
  slider("winters-dark", (v) => `${v}mA`, (v) => change({ darkA: v / 1000 }));
  slider("winters-crank", (v) => `${v}A`, (v) => change({ crankA: v }));
  const label = (v: number) =>
    v === 0 ? "新品" : v === YEARS * 12 ? "10年後" : when(Math.ceil((v * DAYS_PER_YEAR) / 12));
  const moveMonth = slider("winters-month", label, (v) => {
    month = v;
    playing = false;
    redraw = true;
  });
  $("winters-play").onclick = () => {
    if (month >= YEARS * 12) month = 0;
    playing = !playing;
  };
  const pick = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    picked.x = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    picked.y = Math.min(1, Math.max(0, 1 - (e.clientY - r.top) / r.height));
    describe();
  };
  canvas.onpointerdown = pick;
  canvas.onpointermove = (e) => { if (e.buttons > 0) pick(e); };

  // ===== 毎コマ =====

  let lastFrame = 0;
  let started = false;
  function frame(now: number) {
    // 10年ぶんの計算は、この地図を初めて見たときに始める（見ない人の端末で計算しない）
    if (!started) {
      started = true;
      void recalculate();
    }
    const dt = Math.min(0.1, (now - lastFrame) / 1000);
    lastFrame = now;
    if (playing) {
      month = Math.min(YEARS * 12, month + dt * 12); // 1秒で1年
      moveMonth(Math.floor(month));
      if (month >= YEARS * 12) playing = false;
      redraw = true;
    }
    $("winters-play").textContent = playing ? "止める" : "年を進める";
    // 0か月は「まだ1日もたっていない」。初日の朝に切れる電池も、色を付けたまま見せる
    const today = month < 1 ? -1 : (Math.floor(month) * DAYS_PER_YEAR) / 12;
    if (renderer) {
      if (fitCanvas(canvas, 3)) redraw = true;
      if (redraw) renderer.draw(today, colors);
    } else if (redraw && onCpu) {
      drawMap(canvas, onCpu, size, today, colors, shadeOf);
    }
    redraw = false;
  }

  new ResizeObserver(() => { if (started && !running) describe(); }).observe($("winters-chart"));
  return { frame, recolor: () => { colors = readMapColors(); redraw = true; } };
}
