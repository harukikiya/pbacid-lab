// 見方1「電池の中をのぞく」: ボタンやつまみと、計算・描画をつなぐ。
//
//   Simulation      時間を進める（simulation.ts）
//   VolumeRenderer  立体を描く（renderer.ts）。WebGPUがなければ drawSlice（renderer-2d.ts）
//   Camera          見る向き（camera.ts）
//   look            切り方と色。ここで持ち、描くときに渡す
//
// 操作は「値を書きかえるだけ」にして、描くのは毎コマの frame に任せる。
// つまみを動かすたびに描くと、1コマのあいだに何度も描いてしまうため。

import { cssColor } from "../colors";
import type { Core, Shape } from "../core";
import { $, choice, fitCanvas, slider } from "../ui";
import { Camera } from "./camera";
import { type Look, VolumeRenderer } from "./renderer";
import { drawSlice } from "./renderer-2d";
import { type Reading, Simulation } from "./simulation";

/**
 * マスの細かさ。どれもマスが立方体になる比にしてある（2 : 7 : 4）。
 * 高さと幅は電極の実寸（114mmと65mm）どおりで、normal なら1マスが約1mm。
 * 極板の間は実際より広い。
 */
const SHAPES: Record<string, Shape> = {
  coarse: { nx: 16, ny: 56, nz: 32 },
  normal: { nx: 32, ny: 112, nz: 64 },
  fine: { nx: 48, ny: 168, nz: 96 },
  finest: { nx: 64, ny: 224, nz: 128 },
};
/** ボタンごとの電流 (A)。放電が正、充電が負。 */
const MOVES: Record<string, number> = { charge: -5, discharge: 10, rest: 0 };
/** 画面の数字を読み直す間隔 (ミリ秒)。 */
const READ_EVERY = 120;

/** 見方1を始める。返すのは、毎コマ呼ぶ関数と、色を読み直す関数。 */
export async function startVolumeView(core: Core, device: GPUDevice | null) {
  const canvas = $<HTMLCanvasElement>("volume-canvas");
  const camera = new Camera();
  // CPUだけのときは、間に合うように粗いマスから始める
  const sim = new Simulation(core, device, SHAPES[device ? "normal" : "coarse"]);
  await sim.restart();
  const renderer = device && await VolumeRenderer.create(device, canvas);
  if (sim.gpu) renderer?.show(sim.gpu);

  const look: Look = {
    cut: { axis: 2, at: 0.6 }, haze: false, range: 0.03, colors: readColors(),
  };
  // 図をなぞったときの働き: 回す、極板を弱らせる、元に戻す
  let finger: "turn" | "paint" | "heal" = "turn";
  let busy = false; // 作り直しているあいだはコマを進めない

  // ===== 操作 =====

  // 「放電・充電・置いておく」のボタンと、電流のつまみは、同じ値を動かす。
  // どちらを触っても setCurrent を通し、もう片方の見た目をそろえる
  const markMove = choice("move", (value) => setCurrent(MOVES[value]));
  const showCurrent = slider("current", amps, (value) => setCurrent(value));
  function setCurrent(value: number) {
    sim.currentA = value;
    showCurrent(value);
    // つまみがボタンと同じ値になったら、そのボタンを選んだ状態にする。なければどれも選ばない
    markMove(Object.keys(MOVES).find((k) => MOVES[k] === value) ?? "");
  }
  setCurrent(MOVES.discharge);

  $<HTMLInputElement>("mixing").onchange = (e) => {
    sim.mixing = (e.target as HTMLInputElement).checked;
  };
  slider("speed", (v) => (v === 0 ? "止める" : `1秒で${v}分`), (v) => { sim.minutesPerSecond = v; });

  // choice の返す関数をその場で呼び、最初に選ばれているボタンを決めている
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

  // マスの細かさを変えたときと、「はじめから」を押したとき。
  // void は「終わるのを待たない」とはっきり書く印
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

  // pointer イベントは、指、マウス、ペンをまとめて扱う
  let last: PointerEvent | null = null; // 直前の位置。指が離れているあいだは null
  const brush = (e: PointerEvent) => {
    const r = canvas.getBoundingClientRect();
    // 画面のpxを、キャンバスの中の −1〜1（上が正）に直してから、極板の場所を求める
    const spot = camera.plateAt(
      ((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2);
    if (spot) sim.paint(spot.side, spot.y, spot.z, finger === "heal");
  };
  canvas.onpointerdown = (e) => {
    last = e;
    canvas.setPointerCapture(e.pointerId); // 指が図の外へ出ても、離すまでは追いかける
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
  //
  // main.ts が画面の書きかえのたびに frame を呼ぶ（ふつう1秒に60回）。1コマの流れは、
  //   刻みを進める命令 → 描く命令 → まとめて submit → ときどき数字を読む
  // 計算も絵もGPUの中で済み、CPUに戻ってくるのは画面の数字だけ。

  let lastFrame = performance.now();
  let waiting = 0; // GPUに頼んで、まだ終わっていないコマの数
  let nextRead = 0; // 次に数字を読む時刻 (ミリ秒)
  let frameS = 1 / 60; // 1コマにかかった時間 (秒) の、ならした値
  let cellsPerS = 0; // 1秒に計算したマスの数の、ならした値
  let shortUntil = 0; // 「硫酸が足りない」の知らせを出しておく時刻 (ミリ秒)

  function frame(now: number) {
    // GPUは頼んだ仕事をためこむ。2コマぶん終わっていなければ、このコマは休む。
    // 休まずに頼みつづけると、絵が操作からどんどん遅れていく
    if (busy || waiting >= 2) return;
    // 別のタブを見ていた後などは間隔がとても長くなる。一気に進まないよう0.2秒で打ち切る
    const dt = Math.min(0.2, Math.max(0.001, (now - lastFrame) / 1000));
    lastFrame = now;
    fitCanvas(canvas);
    camera.aspect = canvas.width / canvas.height;
    const { nx, ny, nz } = sim.shape;
    // x += (新しい値 − x) × 0.1 は、急な変化をならす書き方。数字のちらつきを抑える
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
    // 数字は毎コマ読まず、0.12秒おきにする。読むには GPU の終わりを待つ必要があり、
    // 待っているあいだもコマは止めない（結果が届いたら show が書きかえる）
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
    // 色の幅を、いまのいちばん大きなずれに合わせる。均一に近いときに、わずかな差まで
    // 濃い色にしないよう、下限を0.01にする。急に変えるとちらつくので、2割ずつ近づける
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

  /** 図の下に出す一言。上から順に見て、最初に当てはまったものを出す。 */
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
  // 20刻みごとに submit する。1つの encoder で続けて進めると、設定値が最後のものに
  // なってしまうため（engine.ts の advance の注意を参照）
  for (let left = warmUp; left > 0; left -= 20) {
    const encoder = device?.createCommandEncoder() ?? null;
    sim.run(encoder, Math.min(left, 20));
    if (encoder) device!.queue.submit([encoder.finish()]);
  }

  return { frame, recolor: () => { look.colors = readColors(); } };
}

/** 図の色を style.css から読む。ライトとダークを切りかえたときに読み直す。 */
function readColors(): Look["colors"] {
  return {
    thin: cssColor("--thin"), even: cssColor("--even"), thick: cssColor("--thick"),
    ground: cssColor("--stage"), line: cssColor("--stage-line"),
  };
}

// 数字を画面の言葉にする小さな関数。
// signed の「−」はハイフンではなくマイナス記号。「+」と同じ幅で並ぶ
const amps = (v: number) => (v === 0 ? "0A" : v > 0 ? `放電 ${v}A` : `充電 ${-v}A`);
const signed = (v: number) => (v >= 0 ? "+" : "−") + Math.abs(v).toFixed(3);
const duration = (s: number) =>
  s < 3600 ? `${Math.floor(s / 60)}分` : `${Math.floor(s / 3600)}時間${Math.floor((s % 3600) / 60)}分`;
const big = (n: number) =>
  n >= 1e8 ? `${(n / 1e8).toFixed(1)}億` : `${Math.round(n / 1e4).toLocaleString("ja-JP")}万`;
