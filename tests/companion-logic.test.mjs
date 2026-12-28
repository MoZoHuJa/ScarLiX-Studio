import assert from "node:assert/strict";
import test from "node:test";
import {
  audioBars,
  audioEffectiveFps,
  defaultCompanionLayer,
  elasticStretch,
  lottieProgress,
  pageForContext,
  planCompanionExport,
  springStep,
  validateCompanion,
} from "../src/lib/companionLogic.js";

const ctx = (over = {}) => ({
  locked: false, meeting: false, agentActive: false,
  gaming: false, idleSeconds: 0, ...over,
});

test("default companion layer is valid", () => {
  assert.deepEqual(validateCompanion(defaultCompanionLayer()), []);
});

test("lock page always wins over meeting and agent", () => {
  const { deck } = defaultCompanionLayer();
  assert.equal(pageForContext(deck, ctx({ locked: true, meeting: true, agentActive: true })).context, "lock");
  assert.equal(pageForContext(deck, ctx({ meeting: true, agentActive: true })).context, "meeting");
  assert.equal(pageForContext(deck, ctx({ agentActive: true })).context, "agent");
  assert.equal(pageForContext(deck, ctx()).context, "normal");
  // Idle with no idle page falls back to normal, never up.
  assert.equal(pageForContext(deck, ctx({ idleSeconds: 9999 })).context, "normal");
});

test("lock page actions and payload action ids are rejected", () => {
  const a = defaultCompanionLayer();
  a.deck.pages[3].tiles[0].actionId = "session-unlock";
  assert.ok(validateCompanion(a).length > 0);
  const b = defaultCompanionLayer();
  b.deck.pages[0].tiles[0].actionId = "rm -rf /";
  assert.ok(validateCompanion(b).length > 0);
});

test("audio needs opt-ins and sleeps to 0 fps", () => {
  const layer = defaultCompanionLayer();
  layer.audio[0].audioOptIn = false;
  assert.ok(validateCompanion(layer).length > 0);
  const mic = defaultCompanionLayer();
  mic.audio[0].source = "input";
  assert.ok(validateCompanion(mic).length > 0);
  mic.audio[0].microphoneOptIn = true;
  assert.deepEqual(validateCompanion(mic), []);
  const audio = defaultCompanionLayer().audio[0];
  assert.equal(audioEffectiveFps(audio, 0, false, false, false), 30);
  assert.equal(audioEffectiveFps(audio, 60, false, false, false), 0);
  assert.equal(audioEffectiveFps(audio, 0, true, false, false), 0);
  assert.equal(audioEffectiveFps(audio, 0, false, true, false), 0);
});

test("audio bars are deterministic and bounded", () => {
  const bars = audioBars(1, 24);
  assert.equal(bars.length, 24);
  assert.ok(bars.every((b) => b >= 0 && b <= 1));
  assert.ok(bars[12] > bars[0]);
  assert.deepEqual(audioBars(Number.NaN, 8), Array(8).fill(0));
});

test("elastic stretch is capped and spring rests", () => {
  const { elastic } = defaultCompanionLayer();
  assert.equal(elasticStretch(elastic, 10000, false), 48);
  assert.equal(elasticStretch(elastic, 100, true), 0);
  let [offset, velocity] = [48, 0];
  for (let i = 0; i < 600 && (offset !== 0 || velocity !== 0); i++) {
    [offset, velocity] = springStep(elastic, offset, velocity, 1 / 60);
  }
  assert.deepEqual([offset, velocity], [0, 0]);
});

test("lottie asset rules and loop rest", () => {
  const layer = defaultCompanionLayer();
  layer.lottie[0].assetName = "../secret.json";
  assert.ok(validateCompanion(layer).length > 0);
  const loop = defaultCompanionLayer();
  loop.lottie[0].trigger = "loop";
  assert.ok(validateCompanion(loop).length > 0);
  loop.lottie[0].loopRestAfterSeconds = 30;
  assert.deepEqual(validateCompanion(loop), []);
  assert.equal(lottieProgress(loop.lottie[0], 5, 2, true), 0);
  assert.equal(lottieProgress(loop.lottie[0], 31, 2, false), 1);
});

test("export is deterministic and serverless", () => {
  const layer = defaultCompanionLayer();
  const a = planCompanionExport(layer);
  const b = planCompanionExport(layer);
  assert.deepEqual(a, b);
  assert.equal(a.files.length, 3);
  assert.ok(a.warnings.some((w) => w.includes("no LAN server")));
  assert.ok(!a.files[0].content.includes("://"));
});
