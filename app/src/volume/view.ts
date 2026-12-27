// 見方1「電池の中をのぞく」: ボタンやつまみと、計算・描画をつなぐ。

import { cssColor } from "../colors";
import type { Core, Shape } from "../core";
import { $, choice, fitCanvas, slider } from "../ui";
import { Camera } from "./camera";
import { type Look, VolumeRenderer } from "./renderer";
import { drawSlice } from "./renderer-2d";
import { type Reading, Simulation } from "./simulation";

/** マスの細かさ。どれもマスが立方体になる比にしてある。 */
const SHAPES: Record<string, Shape> = {
  coarse: { nx: 16, ny: 56, nz: 32 },
  normal: { nx: 32, ny: 112, nz: 64 },
  fine: { nx: 48, ny: 168, nz: 96 },
  finest: { nx: 64, ny: 224, nz: 128 },
};
const MOVES: Record<string, number> = { charge: -5, discharge: 10, rest: 0 };
/** 画面の数字を読み直す間隔 (ミリ秒)。 */
const READ_EVERY = 120;

export async function startVolumeView(core: Core, device: GPUDevice | null) {
  const canvas = $<HTMLCanvasElement>("volume-canvas");
  const camera = new Camera();
  const sim = new Simulation(core, device, SHAPES[device ? "normal" : "coarse"]);
  await sim.restart();
  const renderer = device && await VolumeRenderer.create(device, canvas);
  if (sim.gpu) renderer?.show(sim.gpu);

  const look: Look = {
    cut: { axis: 2, at: 0.6 }, haze: false, range: 0.03, colors: readColors(),
  };
  let finger: "turn" | "paint" | "heal" = "turn";
  let busy = false; // 作り直しているあいだはコマを進めない

  // ===== 操作 =====

  const markMove = choice("move", (value) => setCurrent(MOVES[value]));
  const showCurrent = slider("current", amps, (value) => setCurrent(value));
  function setCurrent(value: number) {
    sim.currentA = value;
    showCurrent(value);
    markMove(Object.keys(MOVES).find((k) => MOVES[k] === value) ?? "");
  }
  setCurrent(MOVES.discharge);

  $<HTMLInputElement>("mixing").onchange = (e) => {
    sim.mixing = (e.target as HTMLInputElement).checked;
  };
  slider("speed", (v) => (v === 0 ? "止める" : `1秒で${v}分`), (v) => { sim.minutesPerSecond = v; });

  choice("cut-axis", (value) => { look.cut.axis = Number(value) as 0 | 1 | 2; })("2");
  slider("cut-at", (v) => `${v}%`, (v) => { look.cut.at = v / 100; });
  $<HTMLInputElement>("haze").onchange = (e) => {
    look.haze = (e.target as HTMLInputElement).checked;
  };

  choice("finger", (value) => {
    finger = value as typeof finger;
    // 塗るときだけ、指でページが動かないようにする
    canvas.style.touchAction = finger === "turn" ? "pan-y" : "none";
  })("turn");

  slider("lug", (v) => (v === 0 ? "なし" : v.toFixed(1)), (v) => sim.setLugBias(v));

  const rebuild = async (shape = sim.shape) => {
    busy = true;
    // 充電は減った所から、放電は満ちた所から始める
    await sim.restart({ shape, soc: sim.currentA < 0 ? 0.4 : 0.9 });
    if (sim.gpu) renderer?.show(sim.gpu);
    busy = false;
  };
  const markDetail = choice("detail", (value) => void rebuild(SHAPES[value]));
  markDetail(device ? "normal" : "coarse");
  const markPlace = choice("volume-place", (value) => void sim.switchTo(value === "gpu"));
  markPlace(device ? "gpu" : "cpu");
  $("restart").onclick = () => void rebuild();

  // ===== 指 =====

  let last: PointerEvent | null = null;
  const brush = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    const spot = camera.plateAt(
      ((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2);
    if (spot) sim.paint(spot.side, spot.y, spot.z, finger === "heal");
  };
  canvas.onpointerdown = (e) => {
    last = e;
    canvas.setPointerCapture(e.pointerId);
    if (finger !== "turn") brush(e);
  };
  canvas.onpointermove = (e) => {
    if (!last) return;
    if (finger === "turn") camera.rotate(e.clientX - last.clientX, e.clientY - last.clientY);
    else brush(e);
    last = e;
  };
  canvas.onpointerup = canvas.onpointercancel = () => { last = null; };

  // ===== 毎コマ =====

  let lastFrame = performance.now();
  let waiting = 0; // GPUに頼んで、まだ終わっていないコマの数
  let nextRead = 0;
  let frameS = 1 / 60;
  let cellsPerS = 0;
  let shortUntil = 0;

  function frame(now: number) {
    // GPUは頼んだ仕事をためこむ。2コマぶん終わっていなければ、このコマは休む
    if (busy || waiting >= 2) return;
    const dt = Math.min(0.2, Math.max(0.001, (now - lastFrame) / 1000));
    lastFrame = now;
    fitCanvas(canvas);
    camera.aspect = canvas.width / canvas.height;
    const { nx, ny, nz } = sim.shape;
    frameS += (dt - frameS) * 0.1;
    if (device && renderer) {
      const encoder = device.createCommandEncoder();
      sim.advance(encoder, dt);
      renderer.draw(encoder, camera, look);
      device.queue.submit([encoder.finish()]);
      waiting++;
      void device.queue.onSubmittedWorkDone().finally(() => { waiting--; });
    } else {
      sim.advance(null, dt);
      drawSlice(canvas, core.acid(), sim.shape, core.meanAcid(sim.soc), look);
    }
    cellsPerS += ((sim.steps * nx * ny * nz) / dt - cellsPerS) * 0.05;
    if (now >= nextRead) {
      nextRead = Infinity; // 読み終わるまで次を頼まない
      sim.read().then((reading) => {
        show(reading, now);
        nextRead = now + READ_EVERY;
      }, () => { nextRead = now + READ_EVERY; });
    }
  }

  function show(r: Reading, now: number) {
    // 硫酸が足りず電流を出しきれないと、残量の見込みと実際がずれる。実際に合わせる
    const actual = core.socOf(r.mean - 1);
    if (Math.abs(actual - sim.soc) > 0.01) {
      if (sim.currentA > 0) shortUntil = now + 1500;
      sim.soc = actual;
    }
    const target = Math.max(0.01, 0.9 * Math.max(r.high - r.mean, r.mean - r.low));
    look.range += (target - look.range) * 0.2;

    $("volume-time").textContent = duration(sim.elapsedS);
    $("volume-soc").textContent = `${(sim.soc * 100).toFixed(0)}%`;
    $("volume-gap").textContent = signed(r.bottom - r.top);
    $("volume-low").textContent = r.low.toFixed(3);
    $("volume-mean").textContent = r.mean.toFixed(3);
    $("volume-high").textContent = r.high.toFixed(3);
    $("volume-cells").textContent = big(cellsPerS);
    $("volume-frames").textContent = `${Math.round(1 / frameS)}`;
    $("volume-note").textContent = status(now);
  }

  function status(now: number) {
    if (now < shortUntil) return "極板のそばの硫酸が足りず、電流を出しきれていません。";
    if (sim.currentA > 0 && sim.soc <= 0.001) return "空になりました。「はじめから」で戻せます。";
    if (sim.currentA < 0 && sim.soc >= 0.999) return "満充電です。置いておくか、かき混ぜてみてください。";
    if (sim.behind > 0.6) return "計算が追いつかず、早送りが遅れています。";
    if (finger !== "turn") return "手前に見えている極板をなぞってください。";
    return "";
  }

  // 開いてすぐ形が見えるように、40分ぶん先に進めておく
  const warmUp = Math.round((40 * 60) / core.rates(false).dt);
  for (let left = warmUp; left > 0; left -= 20) {
    const encoder = device?.createCommandEncoder() ?? null;
    sim.run(encoder, Math.min(left, 20));
    if (encoder) device!.queue.submit([encoder.finish()]);
  }

  return { frame, recolor: () => { look.colors = readColors(); } };
}

function readColors(): Look["colors"] {
  return {
    thin: cssColor("--thin"), even: cssColor("--even"), thick: cssColor("--thick"),
    ground: cssColor("--stage"), line: cssColor("--stage-line"),
  };
}

const amps = (v: number) => (v === 0 ? "0A" : v > 0 ? `放電 ${v}A` : `充電 ${-v}A`);
const signed = (v: number) => (v >= 0 ? "+" : "−") + Math.abs(v).toFixed(3);
const duration = (s: number) =>
  s < 3600 ? `${Math.floor(s / 60)}分` : `${Math.floor(s / 3600)}時間${Math.floor((s % 3600) / 60)}分`;
const big = (n: number) =>
  n >= 1e8 ? `${(n / 1e8).toFixed(1)}億` : `${Math.round(n / 1e4).toLocaleString("ja-JP")}万`;
