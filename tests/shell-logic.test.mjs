import { test } from "node:test";
import assert from "node:assert/strict";
import {
  canExecuteSwitch,
  planNeedsStopConfirmation,
  supportLabel,
  targetPreviewVars,
  verifiedActionCount,
} from "../src/lib/shellLogic.js";

const planWithStop = {
  blockers: [],
  steps: [{ kind: "stop-current", requiresConfirmation: true }],
};
const planNoStop = {
  blockers: [],
  steps: [{ kind: "start-target", requiresConfirmation: false }],
};

test("switch execution requires explicit stop confirmation", () => {
  assert.equal(planNeedsStopConfirmation(planWithStop), true);
  assert.equal(canExecuteSwitch(planWithStop, false), false);
  assert.equal(canExecuteSwitch(planWithStop, true), true);
  assert.equal(canExecuteSwitch(planNoStop, false), true);
});

test("blockers always refuse execution", () => {
  assert.equal(
    canExecuteSwitch({ ...planNoStop, blockers: ["no verified start"] }, true),
    false,
  );
  assert.equal(canExecuteSwitch(null, true), false);
});

test("verified actions and support labels are honest", () => {
  const descriptor = {
    actions: [
      { verified: true, argv: ["dms", "ipc"] },
      { verified: false, argv: undefined },
      { verified: true, argv: [] },
    ],
  };
  assert.equal(verifiedActionCount(descriptor), 1);
  assert.equal(supportLabel("unknown"), "support unknown");
  assert.equal(supportLabel("not-installed"), "not installed");
});

test("picker preview is themed from target tokens with fallbacks", () => {
  const vars = targetPreviewVars({ colors: { primary: "#ff0000" } });
  assert.equal(vars["--shell-preview-primary"], "#ff0000");
  assert.equal(vars["--shell-preview-background"], "#10131c");
});
