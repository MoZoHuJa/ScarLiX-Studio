import type { Readable, Writable } from "svelte/store";

export type Locale = "en" | "sk";
export type TranslateParams = Record<string, string | number>;
export type Translator = (key: string, params?: TranslateParams) => string;

export declare const SUPPORTED_LOCALES: Locale[];
export declare const DEFAULT_LOCALE: Locale;
export declare const LOCALE_STORAGE_KEY: string;
export declare const messages: Record<Locale, Record<string, string>>;

export declare function isSupportedLocale(value: unknown): value is Locale;
export declare function detectLocale(
  language: string | string[] | null | undefined,
): Locale;
export declare function loadStoredLocale(
  storage: Pick<Storage, "getItem"> | null | undefined,
): Locale | null;
export declare function storeLocale(
  storage: Pick<Storage, "setItem"> | null | undefined,
  locale: string,
): boolean;
export declare function resolveInitialLocale(options?: {
  stored?: string | null;
  language?: string | string[] | null;
}): Locale;
export declare function translate(
  locale: string,
  key: string,
  params?: TranslateParams,
): string;
export declare function createLocaleStore(options?: {
  storage?: Pick<Storage, "getItem" | "setItem"> | null;
  language?: string | string[] | null;
  persist?: boolean;
}): Writable<Locale>;

export declare const locale: Writable<Locale>;
export declare function setLocale(next: string): void;
export declare const t: Readable<Translator>;
