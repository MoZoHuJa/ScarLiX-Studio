/// <reference types="svelte" />
/// <reference types="vite/client" />

// Monaco 0.58 exports map exposes the JSON contribution at runtime
// but ships no declaration file for the subpath.
declare module "monaco-editor/language/json/monaco.contribution";
