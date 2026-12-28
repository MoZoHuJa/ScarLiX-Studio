import { test } from "node:test";
import assert from "node:assert/strict";
import {
  initialLifecycleState,
  lifecycleTick,
  referenceLayout,
  serviceCatalog,
  validateContract,
  withWasmLayout,
} from "../src/lib/widgetSdkLogic.js";

test("catalog is weather, system, Docker and every contract validates", () => {
  const catalog = serviceCatalog();
  assert.deepEqual(
    catalog.map((e) => e.id),
    ["weather", "system", "docker"],
  );
  for (const entry of catalog) {
    assert.equal(entry.backend, "local");
    assert.deepEqual(validateContract(entry.contract), [], entry.id);
  }
});

test("bad contracts are hard rejected", () => {
  const base = serviceCatalog()[1].contract;
  const cases = [
    (c) => c.capabilities.push("root.everything"),
    (c) => c.permissions.push("network.http"),
    (c) => (c.permissions = []),
    (c) => (c.lifecycle.activation = "always"),
    (c) => (c.lifecycle.suspendWhenHidden = false),
    (c) => (c.service.backend = "frontend"),
    (c) => (c.apiKey = "sk-secret"),
    (c) => c.dataProviders.push("weather.temperature"),
  ];
  for (const mutate of cases) {
    const contract = JSON.parse(JSON.stringify(base));
    mutate(contract);
    assert.ok(validateContract(contract).length > 0);
  }
});

test("api-key contract carries a reference, never a key", () => {
  const contract = JSON.parse(JSON.stringify(serviceCatalog()[0].contract));
  contract.service.credential = "api-key";
  contract.service.credentialRef = "weather-api-key";
  contract.service.endpointHost = "api.openweathermap.org";
  assert.deepEqual(validateContract(contract), []);
  contract.service.credentialRef = "sk-live-secret";
  assert.ok(validateContract(contract).length > 0);
});

test("reference layout matches the Rust/WASM algorithm", () => {
  assert.deepEqual(referenceLayout(800, 400, 6), {
    columns: 4,
    rows: 2,
    gapPx: 12,
    cellWidthPx: 185,
    cellHeightPx: 182,
    fuelConsumed: 0,
  });
  assert.equal(referenceLayout(200, 600, 4).columns, 1);
  assert.equal(referenceLayout(0, 400, 4), null);
  assert.equal(referenceLayout(800, 400, 0), null);
  const wasm = withWasmLayout(serviceCatalog()[1].contract);
  assert.deepEqual(validateContract(wasm), []);
});

test("lifecycle runs only while in use", () => {
  const policy = serviceCatalog()[1].contract.lifecycle;
  let state = initialLifecycleState();
  let result = lifecycleTick(state, policy, 0, false, false);
  assert.equal(result.decision.shouldRun, false);
  assert.equal(result.decision.shouldRefresh, false);
  result = lifecycleTick(result.state, policy, 1000, true, true);
  assert.equal(result.decision.state, "active");
  assert.equal(result.decision.shouldRefresh, true);
  result = lifecycleTick(result.state, policy, 60000, false, true);
  assert.equal(result.decision.state, "suspended");
  assert.equal(result.decision.shouldRefresh, false);
  result = lifecycleTick(
    result.state,
    policy,
    60000 + policy.idleTimeoutMs,
    false,
    false,
  );
  assert.equal(result.decision.state, "dormant");
  assert.equal(result.state.refreshCount, 1);
});
