// 見方3「残量を当てる」: ボタンやつまみと、計算・描画をつなぐ。
//
// 大きな流れは見方2（../fleet/view.ts）と同じ。条件が変わったときだけ全部を計算し直す。
//
//   つまみ → 条件をRustに渡す → recalculate → 1日ずつGPUで計算 → 地図が1日ずつ進む
//                                     └→ 選んだ1台だけをRustで計算 → グラフと外れの表
//
// 縦に長いページにならないよう、地図の下は「この1台」「条件」などを切りかえて出す。

import { cssColor } from "../colors";
import type { Core, RaceTuning } from "../core";
import { $, choice, fitCanvas, slider } from "../ui";
import { nearest, socChart } from "./chart";
import { DAYS, RaceGpu } from "./engine";
import { ERRORS, METHOD_NAMES, points } from "./labels";
import { drawMap, type MissColors, RaceRenderer, shareWithin } from "./renderer";

/** 車の使い方。値は、Rustの `Usage::ALL` の番号。 */
const USAGES: Record<string, number> = { commute: 0, delivery: 1, parked: 2 };

/** 大きな数を「4.2億」「6,500万」のように書く。 */
const manyOf = (n: number) =>
  n >= 1e8 ? `${(n / 1e8).toFixed(1)}億` : `${Math.round(n / 1e4).toLocaleString("ja-JP")}万`;

/** 見方3を始める。返すのは、毎コマ呼ぶ関数と、色を読み直す関数。 */
export async function startEstimateView(core: Core, device: GPUDevice | null) {
  const maps = $("race-maps");
  const canvases = [...maps.querySelectorAll("canvas")];
  const shares = [...maps.querySelectorAll("output")];
  const pins = [...maps.querySelectorAll<HTMLElement>(".pin")];
  const renderer = device && await RaceRenderer.create(device, canvases);

  core.newRace();
  const ranges = core.raceRanges();
  const base = ranges.map((r) => r.usual); // 軸に選ばなかったずれの、いまの大きさ
  const tuning: RaceTuning = { restMin: 60, observerH: 8, observerI: 0, kalmanMv: 40 };
  let axes: [number, number] = [0, 1]; // 横軸と縦軸の、ずれの番号
  // CPUだけのときは数を減らす。1台の計算が重いので、6万台では何十秒も待つことになる
  let size = device ? 256 : 48;
  // .wgsl の翻訳に失敗したら始めに分かるよう、計算の係だけは先に作る
  let gpu = device && await RaceGpu.create(device, size);
  if (gpu) renderer!.show(gpu);
  const onCpu: Float32Array[] = []; // CPUで計算した、日ごとの結果
  let done = 0; // 何日目まで計算が終わったか
  let today = DAYS - 1; // 地図で見ている日（0から）
  let method = 3; // 選んでいる推定
  let picked = { x: 0, y: 0 }; // 選んでいる電池（地図の中の割合、0〜1）
  let one: ReturnType<Core["raceOne"]> | null = null; // その電池の2週間
  let cursor: number | null = null; // グラフでさわっている所
  let colors = readColors();
  let playing = false;
  let redraw = true;

  /** 見せる日。計算の途中なら、終わったところまで。 */
  const shownDay = () => Math.min(today, done - 1);

  // ===== 計算 =====

  let running = false;
  let again = false;
  /** 全部を計算し直す。計算中に呼ばれたら、その計算をやめて、新しい条件で始める。 */
  async function recalculate() {
    again = true;
    if (running) return;
    running = true;
    while (again) {
      again = false;
      core.setRaceAxes(size, ...axes);
      describe(); // 1台の計算はすぐ終わるので、地図を待たずに先に見せる
      const start = performance.now();
      done = 0;
      const onDay = (day: number) => {
        done = day + 1;
        redraw = true;
        $("race-status").textContent = `計算中… ${done}日目`;
        return !again;
      };
      if (device && renderer) {
        if (gpu?.size !== size) {
          gpu?.destroy();
          gpu = await RaceGpu.create(device, size);
          renderer.show(gpu);
        }
        await gpu.run(core, onDay);
      } else {
        core.startRace();
        for (let day = 0; day < DAYS; day++) {
          onCpu[day] = core.raceDay(day).slice();
          const go = onDay(day);
          await new Promise(requestAnimationFrame); // 画面とほかの操作に順番をゆずる
          if (!go) break;
        }
      }
      if (again) continue; // 途中でやめたので、時間も割合も出さない
      const ms = performance.now() - start;
      const steps = size ** 2 * core.raceDays()[DAYS];
      $("race-status").textContent =
        `${(size ** 2).toLocaleString("ja-JP")}台の2週間、のべ${manyOf(steps)}刻みを${(ms / 1000).toFixed(1)}秒で計算（${gpu ? "GPU" : "CPU"}）`;
      await countShares();
    }
    running = false;
  }

  /** 見ている日に、±5ポイントに収まった電池の割合を数えて、地図の見出しに出す。 */
  async function countShares() {
    const day = shownDay();
    if (day < 0) return;
    const misses = gpu ? await gpu.readDay(day) : onCpu[day];
    if (day !== shownDay()) return; // 読んでいるあいだに日が変わった。新しいほうに任せる
    shareWithin(misses).forEach((share, i) => { shares[i].textContent = `${Math.round(share * 100)}%`; });
  }

  // ===== 選んだ1台 =====

  /** 選んだ電池を計算し直す。いつもRust（CPU）でする。 */
  function describe() {
    const [x, y] = [picked.x, picked.y].map((v) => Math.round(v * (size - 1)));
    one = core.raceOne(x, y);
    cursor = null;
    // 地図の上の印。4枚とも同じ電池を指す
    for (const pin of pins) {
      pin.style.left = `${picked.x * 100}%`;
      pin.style.bottom = `${picked.y * 100}%`;
    }
    $("race-one").textContent = axes.map((axis, i) => {
      const { low, high } = ranges[axis];
      return `${ERRORS[axis].name} ${ERRORS[axis].show(low + (high - low) * (i ? picked.y : picked.x))}`;
    }).join("、");
    showOne();
  }

  /** 選んだ電池の外れの表とグラフを、見ている日と推定に合わせて書き直す。 */
  function showOne() {
    if (!one) return;
    const misses = one.worst[today];
    $("race-day").textContent = `${today + 1}日目でいちばんの外れ（ポイント）`;
    rows.forEach((row, i) => {
      row.setAttribute("aria-pressed", String(i === method));
      const bar = row.querySelector<HTMLElement>("i")!;
      // 棒は真ん中から左右へ伸びる。30ポイントで端に届く
      const length = Math.min(Math.abs(misses[i]) / 0.3, 1) * 50;
      bar.className = misses[i] > 0 ? "more" : "less";
      bar.style.width = `${length}%`;
      bar.style.left = misses[i] > 0 ? "50%" : `${50 - length}%`;
      row.querySelector("b")!.textContent = points(misses[i]);
    });
    const box = $("race-chart");
    box.innerHTML = socChart(one.points, method, today, cursor, Math.max(260, box.clientWidth));
    const p = cursor === null ? null : one.points[cursor];
    $("race-key").textContent = METHOD_NAMES[method];
    $("race-read").textContent = p
      ? `${Math.floor(p.day) + 1}日目の${Math.floor((p.day % 1) * 24)}時: ほんとう ${(p.truth * 100).toFixed(1)}%、${METHOD_NAMES[method]} ${(p.guesses[method] * 100).toFixed(1)}%`
      : "グラフをさわると、その時刻の値が出ます。";
  }

  // 外れの表。行がそのまま、推定を選ぶボタンになる
  const rows = METHOD_NAMES.map((name, i) => {
    const row = document.createElement("button");
    row.innerHTML = `<span>${name}</span><span class="track"><i></i></span><b></b>`;
    row.onclick = () => { method = i; showOne(); };
    return row;
  });
  $("race-rows").append(...rows);

  // グラフをさわったら、いちばん近い時刻の値を出す
  const chart = $("race-chart");
  chart.onpointerdown = chart.onpointermove = (e) => {
    if (!one || (e.type === "pointermove" && e.pointerType === "touch" && e.buttons === 0)) return;
    const r = chart.getBoundingClientRect();
    cursor = nearest(one.points, e.clientX - r.left, r.width);
    showOne();
  };

  // ===== 地図の操作 =====

  canvases.forEach((canvas, i) => {
    const pick = (e: PointerEvent) => {
      const r = canvas.getBoundingClientRect();
      picked = {
        x: Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)),
        y: Math.min(1, Math.max(0, 1 - (e.clientY - r.top) / r.height)),
      };
      method = i; // さわった地図の推定をグラフに出す
      describe();
    };
    canvas.onpointerdown = pick;
    canvas.onpointermove = (e) => { if (e.buttons > 0) pick(e); };
  });

  const moveToday = slider("race-today", (v) => `${v}日目`, (v) => {
    playing = false;
    setToday(v - 1);
  });
  function setToday(day: number) {
    today = day;
    redraw = true;
    showOne();
    void countShares();
  }
  $("race-play").onclick = () => {
    playing = !playing;
    if (playing && today >= DAYS - 1) { moveToday(1); setToday(0); }
  };

  choice("race-usage", (value) => {
    core.setRaceUsage(USAGES[value]);
    void recalculate();
  })("commute");

  // 地図の下の切りかえ。選んだものだけを出す
  const pages = [...$("race-pages").children] as HTMLElement[];
  const turn = (name: string) => {
    for (const page of pages) page.hidden = page.id !== `race-${name}`;
    if (name === "car") showOne(); // 隠れているあいだは幅が0なので、出てから描き直す
  };
  choice("race-turn", turn)("car");
  turn("car");

  // ===== 条件 =====

  // つまみは0〜100の目盛りにして、ずれの範囲へ直す（範囲はRustにだけ書く）
  const ratio = (i: number) => ((base[i] - ranges[i].low) / (ranges[i].high - ranges[i].low)) * 100;
  const sliders = ERRORS.map((error, i) => {
    const row = document.createElement("label");
    row.className = "ctl";
    row.innerHTML = `<span>${error.name} <output id="race-error-${i}-value"></output></span>
      <input id="race-error-${i}" type="range" min="0" max="100" step="1" value="${ratio(i)}">`;
    $("race-errors").append(row);
    const real = (v: number) => ranges[i].low + ((ranges[i].high - ranges[i].low) * v) / 100;
    slider(`race-error-${i}`, (v) => error.show(real(v)), (v) => {
      base[i] = real(v);
      core.setRaceBase(i, base[i]);
      void recalculate();
    });
    return row;
  });

  // 横軸と縦軸。もう片方と同じずれを選んだら、2つを入れかえる（同じ軸が2本では地図にならない）
  const selects = (["race-x", "race-y"] as const).map((id, which) => {
    const select = $<HTMLSelectElement>(id);
    select.append(...ERRORS.map((error, i) => new Option(error.name, String(i))));
    select.onchange = () => {
      const [mine, other] = [Number(select.value), axes[1 - which]];
      const swapped = mine === other ? axes[which] : other;
      axes = which === 0 ? [mine, swapped] : [swapped, mine];
      showAxes();
      void recalculate();
    };
    return select;
  });
  function showAxes() {
    axes.forEach((axis, i) => {
      selects[i].value = String(axis);
      const { low, high, usual } = ranges[axis];
      const side = i ? "y" : "x";
      $(`race-${side}-low`).textContent = ERRORS[axis].show(low);
      $(`race-${side}-name`).textContent = ERRORS[axis].name;
      $(`race-${side}-high`).textContent = ERRORS[axis].show(high);
      // 選ぶ電池は、ふつうの大きさのずれから始める
      picked = { ...picked, [side]: (usual - low) / (high - low) };
    });
    // 軸に選んだずれは地図が全部の値を見せているので、つまみはいらない
    sliders.forEach((row, i) => { row.hidden = axes.includes(i); });
  }

  const tune = (part: Partial<RaceTuning>) => {
    Object.assign(tuning, part);
    core.tuneRace(tuning);
    void recalculate();
  };
  slider("race-rest", (v) => `${v}分 × 3`, (v) => tune({ restMin: v }));
  slider("race-pull", (v) => `${v}時間`, (v) => tune({ observerH: v }));
  // I項は10倍ごとに効きかたが変わるので、つまみ1つで10倍ずつ動かす。左端は「なし」
  slider("race-i", (v) => (v === 0 ? "なし" : `${10 ** (v - 1)}倍`), (v) => {
    tune({ observerI: v === 0 ? 0 : 1e-10 * 10 ** (v - 1) });
  });
  slider("race-doubt", (v) => `${v}mV`, (v) => tune({ kalmanMv: v }));

  choice("race-size", (value) => {
    size = Number(value);
    void recalculate();
  })(String(size));

  // ===== 毎コマ =====

  let lastFrame = 0;
  let waited = 0;
  let opened = false;
  function frame(now: number) {
    // frame は、この見方が画面に出ているときだけ呼ばれる。計算は最初に開かれたときに始める。
    // ページを開いてすぐに計算すると、終わるまで、ほかの見方とタブが動き出せない
    if (!opened) {
      opened = true;
      void recalculate();
    }
    waited += Math.min(0.1, (now - lastFrame) / 1000);
    lastFrame = now;
    if (playing && waited > 0.5) { // 1秒に2日
      waited = 0;
      const next = today + 1;
      moveToday(next + 1);
      setToday(next);
      if (next >= DAYS - 1) playing = false;
    }
    $("race-play").textContent = playing ? "止める" : "日を進める";
    const day = shownDay();
    if (day < 0) return;
    if (renderer) {
      for (const canvas of canvases) if (fitCanvas(canvas, 3)) redraw = true;
      if (redraw) renderer.draw(day, colors);
    } else if (redraw) {
      canvases.forEach((canvas, i) => drawMap(canvas, onCpu[day], size, i, colors));
    }
    redraw = false;
  }

  showAxes();
  new ResizeObserver(showOne).observe($("race-chart"));
  return { frame, recolor: () => { colors = readColors(); redraw = true; } };
}

/** 地図の色を style.css から読む。 */
function readColors(): MissColors {
  return {
    less: cssColor("--thin"), even: cssColor("--even"), more: cssColor("--thick"),
    line: cssColor("--map-line"),
  };
}
