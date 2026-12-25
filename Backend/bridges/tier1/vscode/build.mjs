// Turns vscode_adapter.ts into extension.js by erasing the types (Node 22.13+).
import { readFileSync, writeFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";

const here = (name) => new URL(name, import.meta.url);
const js = stripTypeScriptTypes(readFileSync(here("vscode_adapter.ts"), "utf8").replace(/\r\n/g, "\n"))
  .split("\n").map((line) => line.trimEnd()).join("\n").replace(/\n{3,}/g, "\n\n");
writeFileSync(here("extension.js"), "// Built from vscode_adapter.ts by `npm run build`. Edit that file instead.\n" + js);
