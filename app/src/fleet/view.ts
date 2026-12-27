// 見方2「始動できる境目の地図」: ボタンやつまみと、計算・描画をつなぐ。
//
// 見方1と違って、時間とともに計算が進むわけではない。条件が変わったときだけ
// recalculate で全部を計算し直し、変わらなければ何もしない。
//
//   つまみ → habit を書きかえる → recalculate → 結果はGPUに置いたまま → 次のコマで描く

import { cssColor } from "../colors";
import type { Core, Habit, MapRange } from "../core";
import { $, choice, fitCanvas, slider } from "../ui";
import { DAYS, FleetGpu } from "./engine";
import { historyChart, placeLabels } from "./labels";
import { drawMap, FleetRenderer, type MapColors } from "./renderer";

/** ボタンごとの使い方。電流は変えず、走行の分だけを変える。 */
const PRESETS: Record<string, Partial<Habit>> = {
  parked: { driveMin: 0, daysPerWeek: 0 },
  short: { driveMin: 10, daysPerWeek: 5 },
  weekend: { driveMin: 40, daysPerWeek: 2 },
};

/** 見方2を始める。返すのは、毎コマ呼ぶ関数と、色を読み直す関数。 */
export async function startFleetView(core: Core, device: GPUDevice | null) {
  const canvas = $<HTMLCanvasElement>("fleet-canvas");
  // GPUなら512×512＝約26万台、CPUだけなら256×256＝約7万台から始める
  const map: MapRange = { size: device ? 512 : 256, coldC: -30, hotC: 40, lowSoc: 0.2, highSoc: 1 };
  const habit: Habit = { darkA: 0.03, crankA: 150, driveMin: 0, daysPerWeek: 0 };
  const renderer = device && await FleetRenderer.create(device, canvas);
  const picked = { x: 0.43, y: 0.75 }; // 選んでいる電池（地図の中の割合）
  let gpu: FleetGpu | null = null;
  let onCpu: Uint32Array | null = null; // CPUで計算した結果の写し
  let useGpu = device !== null;
  let colors = readColors();
  let today = 0; // 何日目の地図か。「日を進める」のあいだは端数も持つ
  let playing = false;
  let redraw = true; // 次のコマで描き直すか。動きがなければ描かず、端末の電力を使わない

  /** 電池の数を変える。配列の大きさが変わるので、GPUのバッファは作り直す。 */
  async function resize(size: number) {
    map.size = size;
    core.newFleet(map);
    core.setHabit(habit);
    if (!device) return;
    gpu?.destroy();
    gpu = await FleetGpu.create(device, map);
    renderer!.show(gpu, size);
  }

  // ===== 計算 =====

  // つまみを速く動かすと計算が重なるので、動いているあいだは「もう一度」とだけ覚えておく
  // （全部を順番に計算すると、指を離したあとも古い条件の計算が続いてしまう）
  let running = false;
  let again = false;
  let wantedSize = map.size;
  /** いまの条件で全部を計算し直す。計算中に呼ばれたら、終わってから最新の条件でもう一度だけ計算する。 */
  async function recalculate() {
    if (running) { again = true; return; }
    running = true;
    do {
      again = false;
      if (map.size !== wantedSize) await resize(wantedSize);
      core.setHabit(habit);
      const start = performance.now();
      if (useGpu && gpu) {
        await gpu.run(core);
      } else {
        // slice で写しを取る。もとの配列はWASMのメモリをのぞく窓で、次の計算で変わってしまう
        onCpu = core.runFleet().slice();
        gpu?.setFailDay(onCpu as Uint32Array<ArrayBuffer>);
      }
      const ms = performance.now() - start;
      $(useGpu ? "fleet-gpu-ms" : "fleet-cpu-ms").textContent = `${ms < 10 ? ms.toFixed(1) : Math.round(ms)}ミリ秒`;
      placeLabels($("fleet-labels"), core, map.size);
      describe();
      redraw = true;
      await new Promise(requestAnimationFrame); // 画面とほかの操作に順番をゆずる
    } while (again);
    running = false;
  }

  /**
   * 選んだ1台のようす。この計算はいつもRust（CPU）でする。
   * 1台なら一瞬で終わるので、GPUから読み戻すのを待つより速い。
   */
  function describe() {
    const x = Math.round(picked.x * (map.size - 1));
    const y = Math.round(picked.y * (map.size - 1));
    const day = core.failDay(x, y);
    const temperature = map.coldC + (map.hotC - map.coldC) * (x / (map.size - 1));
    const soc = map.lowSoc + (map.highSoc - map.lowSoc) * (y / (map.size - 1));
    // 気温ごとの値は1列に5つ。合否の目安は3番目（Rustの Climate の pass_v）
    const pass = core.fleetClimates()[x * 5 + 2];
    $("pin").style.left = `${picked.x * 100}%`;
    $("pin").style.bottom = `${picked.y * 100}%`;
    $("one-title").textContent = `${minus(Math.round(temperature))}℃、最初の残量${Math.round(soc * 100)}%の1台`;
    $("one-result").textContent = day === 0
      ? "最初の朝から始動できません。"
      : day >= DAYS ? "1年たっても始動できます。" : `${day}日目の朝に始動できなくなります。`;
    // グラフの日数。切れる日の少し先まで見せる。1年もつなら最初の90日
    const span = Math.min(DAYS, Math.max(14, day >= DAYS ? 90 : day + 4));
    const box = $("one-chart");
    box.innerHTML = historyChart(core.history(x, y, span), pass, Math.max(260, box.clientWidth));
  }

  // ===== 操作 =====

  const change = (part: Partial<Habit>) => {
    Object.assign(habit, part);
    void recalculate();
  };
  const markPreset = choice("habit", (value) => {
    change(PRESETS[value]);
    moveDrive(habit.driveMin);
    moveDays(habit.daysPerWeek);
  });
  markPreset("parked");
  // つまみを手で動かしたら、もうどのボタンの使い方でもないので、選択を外す
  const byHand = (part: Partial<Habit>) => {
    markPreset("");
    change(part);
  };
  const moveDrive = slider("drive", (v) => `${v}分`, (v) => byHand({ driveMin: v }));
  const moveDays = slider("days", (v) => (v === 0 ? "乗らない" : `週${v}日`), (v) => byHand({ daysPerWeek: v }));
  slider("dark", (v) => `${v}mA`, (v) => change({ darkA: v / 1000 }));
  slider("crank", (v) => `${v}A`, (v) => change({ crankA: v }));
  const moveToday = slider("today", (v) => (v === 0 ? "最初の朝" : `${v}日目の朝`), (v) => {
    today = v;
    playing = false;
    redraw = true;
  });
  $("play").onclick = () => {
    if (today >= 60) today = 0;
    playing = !playing;
  };
  choice("fleet-size", (value) => {
    wantedSize = Number(value);
    void recalculate();
  })(String(map.size));
  choice("fleet-place", (value) => {
    useGpu = value === "gpu";
    void recalculate();
  })(device ? "gpu" : "cpu");

  // さわった場所を、地図の中の割合（0〜1、上が1）に直す
  const pick = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    picked.x = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    picked.y = Math.min(1, Math.max(0, 1 - (e.clientY - r.top) / r.height));
    describe();
  };
  canvas.onpointerdown = pick;
  // buttons が0より大きいのは、押したまま動かしているとき（マウスを乗せただけでは変えない）
  canvas.onpointermove = (e) => { if (e.buttons > 0) pick(e); };

  // ===== 毎コマ =====

  let lastFrame = 0;
  function frame(now: number) {
    const dt = Math.min(0.1, (now - lastFrame) / 1000);
    lastFrame = now;
    if (playing) {
      today = Math.min(60, today + dt * 8); // 1秒で8日
      // つまみの見た目だけを動かす。onMove は呼ばれないので、再生は止まらない
      moveToday(Math.floor(today));
      if (today >= 60) playing = false;
      redraw = true;
    }
    $("play").textContent = playing ? "止める" : "日を進める";
    if (renderer && gpu) {
      if (fitCanvas(canvas, 3)) redraw = true;
      if (redraw) renderer.draw(Math.floor(today), colors);
    } else if (redraw && onCpu) {
      drawMap(canvas, onCpu, map.size, Math.floor(today), colors);
    }
    redraw = false;
  }

  await resize(map.size);
  await recalculate();
  // 画面の幅が変わったら（縦横の持ちかえなど）、グラフを描き直す。
  // タブの切りかえで初めて表示されたときも、ここで正しい幅になる
  new ResizeObserver(describe).observe($("one-chart"));
  return { frame, recolor: () => { colors = readColors(); redraw = true; } };
}

/** 画面用に、ハイフンをマイナス記号へ変える。 */
const minus = (v: number) => String(v).replace("-", "−");

/** 地図の色を style.css から読む。 */
function readColors(): MapColors {
  return {
    soon: cssColor("--soon"), long: cssColor("--long"), dead: cssColor("--dead"),
    line: cssColor("--map-line"),
  };
}
