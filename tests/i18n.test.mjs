import { test } from "node:test";
import assert from "node:assert/strict";
import {
  createLocaleStore,
  detectLocale,
  isSupportedLocale,
  loadStoredLocale,
  LOCALE_STORAGE_KEY,
  messages,
  resolveInitialLocale,
  storeLocale,
  SUPPORTED_LOCALES,
  translate,
} from "../src/lib/i18n.js";

test("catalogs are complete: SK has exactly the EN keys", () => {
  const en = Object.keys(messages.en).sort();
  const sk = Object.keys(messages.sk).sort();
  assert.deepEqual(sk, en);
  assert.ok(en.length > 500, `expected a full UI catalog, got ${en.length}`);
  for (const locale of SUPPORTED_LOCALES) {
    for (const [key, value] of Object.entries(messages[locale])) {
      assert.equal(typeof value, "string", `${locale}:${key}`);
      assert.ok(value.length > 0, `${locale}:${key} is empty`);
    }
  }
});

test("placeholders match between EN and SK", () => {
  const placeholders = (text) =>
    [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
  for (const key of Object.keys(messages.en)) {
    assert.deepEqual(
      placeholders(messages.sk[key]),
      placeholders(messages.en[key]),
      `placeholder mismatch for ${key}`,
    );
  }
});

test("translate fills params and falls back to English, then the key", () => {
  assert.equal(translate("en", "nav.environment"), "Environment");
  assert.equal(translate("sk", "nav.environment"), "Prostredie");
  assert.equal(
    translate("sk", "project.created", { name: "Demo", path: "/tmp/demo" }),
    "Projekt „Demo“ vytvorený v /tmp/demo.",
  );
  // Unknown locale uses the default catalog.
  assert.equal(translate("de", "nav.environment"), "Environment");
  // Missing key degrades to the key itself, never throws.
  assert.equal(translate("sk", "no.such.key"), "no.such.key");
  // Unknown placeholders stay untouched.
  assert.equal(
    translate("en", "project.created", { name: "Demo" }),
    "Project “Demo” created at {path}.",
  );
});

test("detectLocale maps system language tags", () => {
  assert.equal(detectLocale("sk"), "sk");
  assert.equal(detectLocale("sk-SK"), "sk");
  assert.equal(detectLocale("SK-sk"), "sk");
  assert.equal(detectLocale("en-US"), "en");
  assert.equal(detectLocale("cs-CZ"), "en");
  assert.equal(detectLocale(["cs-CZ", "sk-SK"]), "sk");
  assert.equal(detectLocale(["de-DE", "fr-FR"]), "en");
  assert.equal(detectLocale(null), "en");
  assert.equal(detectLocale(undefined), "en");
  assert.equal(detectLocale(""), "en");
});

test("persisted choice wins over the system language", () => {
  assert.equal(
    resolveInitialLocale({ stored: "en", language: "sk-SK" }),
    "en",
  );
  assert.equal(
    resolveInitialLocale({ stored: "sk", language: "en-US" }),
    "sk",
  );
  assert.equal(
    resolveInitialLocale({ stored: "xx", language: "sk-SK" }),
    "sk",
  );
  assert.equal(resolveInitialLocale({ language: "sk-SK" }), "sk");
  assert.equal(resolveInitialLocale(), "en");
});

function fakeStorage(initial = {}) {
  const data = new Map(Object.entries(initial));
  return {
    getItem: (key) => (data.has(key) ? data.get(key) : null),
    setItem: (key, value) => data.set(key, String(value)),
    data,
  };
}

test("persistence round-trips through storage", () => {
  const storage = fakeStorage();
  assert.equal(loadStoredLocale(storage), null);
  assert.equal(storeLocale(storage, "sk"), true);
  assert.equal(storage.data.get(LOCALE_STORAGE_KEY), "sk");
  assert.equal(loadStoredLocale(storage), "sk");
  // Unsupported values are neither stored nor loaded.
  assert.equal(storeLocale(storage, "de"), false);
  assert.equal(loadStoredLocale(fakeStorage({ [LOCALE_STORAGE_KEY]: "de" })), null);
  // Broken storage never throws.
  const broken = {
    getItem() {
      throw new Error("denied");
    },
    setItem() {
      throw new Error("denied");
    },
  };
  assert.equal(loadStoredLocale(broken), null);
  assert.equal(storeLocale(broken, "sk"), false);
  assert.equal(loadStoredLocale(null), null);
});

test("locale store notifies, validates and persists", () => {
  const storage = fakeStorage();
  const store = createLocaleStore({ storage, language: "sk-SK" });
  const seen = [];
  const unsubscribe = store.subscribe((value) => seen.push(value));
  assert.deepEqual(seen, ["sk"]); // system language, nothing stored yet

  store.set("en");
  assert.deepEqual(seen, ["sk", "en"]);
  assert.equal(storage.data.get(LOCALE_STORAGE_KEY), "en");

  store.set("en"); // no change, no notification
  store.set("de"); // unsupported, ignored
  assert.deepEqual(seen, ["sk", "en"]);

  store.update((current) => (current === "en" ? "sk" : "en"));
  assert.deepEqual(seen, ["sk", "en", "sk"]);

  unsubscribe();
  store.set("en");
  assert.deepEqual(seen, ["sk", "en", "sk"]);
});

test("locale store starts from the persisted choice", () => {
  const storage = fakeStorage({ [LOCALE_STORAGE_KEY]: "en" });
  const store = createLocaleStore({ storage, language: "sk-SK" });
  let current;
  store.subscribe((value) => (current = value))();
  assert.equal(current, "en");
  assert.equal(isSupportedLocale("sk"), true);
  assert.equal(isSupportedLocale("cs"), false);
});
