import { test } from "node:test";
import assert from "node:assert/strict";
import {
  KIOSK_THEMES,
  defaultKioskLayer,
  planKioskExport,
  privacyManifest,
  validateKiosk,
} from "../src/lib/kioskLogic.js";

test("default kiosk layer validates", () => {
  assert.deepEqual(validateKiosk(defaultKioskLayer()), []);
});

test("export without confirmation contains no payload", () => {
  const layer = defaultKioskLayer();
  const plan = planKioskExport(
    layer,
    KIOSK_THEMES.violet,
    [{ actionId: "open-terminal", payload: "secret-command --token hunter2" }],
    [],
  );
  const all = plan.files.map((f) => f.content).join("");
  assert.ok(!all.includes("hunter2"));
  assert.ok(plan.excluded.includes("open-terminal"));
});

test("confirmed payload exports as a Dekko app item, deterministically", () => {
  const layer = defaultKioskLayer();
  const bindings = [{ actionId: "open-terminal", payload: "alacritty" }];
  const plan = planKioskExport(layer, KIOSK_THEMES.sand, bindings, ["open-terminal"]);
  assert.ok(plan.files[0].content.includes('"app": "alacritty"'));
  assert.ok(plan.files[0].content.includes('"onLock": true'));
  assert.deepEqual(
    planKioskExport(layer, KIOSK_THEMES.sand, bindings, ["open-terminal"]).files,
    plan.files,
  );
});

test("destructive and sensitive rules are hard", () => {
  const layer = defaultKioskLayer();
  layer.pages[0].tiles.push({
    id: "lock", label: "Lock", tapActionId: "lock-pc", confirm: "none",
  });
  layer.pages.push({
    id: "tasks", name: "Tasks", template: "tasks", tiles: [], dockTiles: [],
    sensitive: true, optIn: false, showOnLock: true,
  });
  const errors = validateKiosk(layer);
  assert.ok(errors.some((e) => e.includes("destructive")));
  assert.ok(errors.some((e) => e.includes("opt-in")));
  assert.ok(errors.some((e) => e.includes("lock")));
});

test("privacy manifest flags lyrics leaving home", () => {
  const layer = defaultKioskLayer();
  layer.parts.musicLyrics = true;
  const music = privacyManifest(layer).find((p) => p.pageId === "music");
  assert.ok(music.leavesHome.some((s) => s.includes("lrclib")));
});
