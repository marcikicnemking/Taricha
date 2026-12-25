// VS Code add-on for Taricha.
//
// Keeps one live link to Taricha's bridge hub (127.0.0.1:8765, JSON lines),
// retrying while Taricha is closed, and answers its read-only requests.
// Only types that can be erased are used, so `npm run build` needs nothing but
// Node: it writes extension.js, the file VS Code loads. License: MIT.

import type * as Net from "net";
import type * as VSCode from "vscode";

declare function require(name: string): any;
declare const module: { exports: any };
declare const __dirname: string;

const net: typeof Net = require("net");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");
const vscode: typeof VSCode = require("vscode");

const HUB_HOST = "127.0.0.1";
const HUB_PORT = 8765;
const BRIDGE_VERSION = "1";
const RETRY_MS = 3000;
const HELLO_CHARS = 65536; // the longest line of a hub that hasn't shown it is Taricha

function getActiveFile() {
  const doc = vscode.window.activeTextEditor?.document;
  return doc ? { path: doc.uri.fsPath, language: doc.languageId, lines: doc.lineCount, unsaved: doc.isDirty } : null;
}

function getSelection() {
  const editor = vscode.window.activeTextEditor;
  return { text: editor ? editor.document.getText(editor.selection).slice(0, 100000) : "" };
}

function getWorkspaceFolder() {
  return { folders: (vscode.workspace.workspaceFolders ?? []).map((f) => ({ name: f.name, path: f.uri.fsPath })) };
}

function getState() {
  const problems = vscode.languages.getDiagnostics().flatMap(([, list]) => list);
  return {
    folder: vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? null,
    file: getActiveFile()?.path ?? null,
    open_files: vscode.workspace.textDocuments.filter((d) => d.uri.scheme === "file").length,
    errors: problems.filter((p) => p.severity === vscode.DiagnosticSeverity.Error).length,
    warnings: problems.filter((p) => p.severity === vscode.DiagnosticSeverity.Warning).length,
  };
}

// Viewer mode: VS Code can't send a picture, so send the lines on screen.
function getView() {
  const editor = vscode.window.activeTextEditor;
  if (!editor) return { text: "No file is open in VS Code.", title: null };
  const seen = editor.visibleRanges;
  const last = seen[seen.length - 1];
  const text = last ? editor.document.getText(new vscode.Range(seen[0].start, last.end)) : "";
  return { text: text.slice(0, 40000), title: editor.document.fileName, line: (seen[0]?.start.line ?? 0) + 1 };
}

const COMMANDS: Record<string, () => unknown> = {
  get_state: getState,
  get_view: getView,
  get_active_file: getActiveFile,
  get_selection: getSelection,
  get_workspace_folder: getWorkspaceFolder,
};

let socket: Net.Socket | null = null;
let retry: ReturnType<typeof setTimeout> | null = null;
let stopped = false;

function answer(message: { command: string; id?: string }, trusted: boolean) {
  const id = message.id ?? "";
  try {
    if (!trusted) throw new Error("VS Code has no command for this yet");
    const run = Object.hasOwn(COMMANDS, message.command) ? COMMANDS[message.command] : null;
    if (!run) throw new Error(`VS Code has no command ${message.command}`);
    return { id, ok: true, result: run(), error: null };
  } catch (e) {
    return { id, ok: false, result: null, error: e instanceof Error ? e.message : String(e) };
  }
}

// The key Taricha put beside this file. Another program could wait on the
// hub's port while Taricha is closed: it must not read what is open here.
function hmac(text: string): string {
  try {
    const key = fs.readFileSync(path.join(__dirname, "link.key"), "ascii").trim();
    return key.length >= 32 ? crypto.createHmac("sha256", key).update(text).digest("hex") : "";
  } catch {
    return "";
  }
}

function connect(): void {
  const s = net.connect(HUB_PORT, HUB_HOST);
  socket = s;
  s.setEncoding("utf8");
  let buffer = "";
  let trusted = false;
  const nonce: string = crypto.randomBytes(16).toString("hex");
  s.on("connect", () => {
    s.write(JSON.stringify({ tool: "vscode", tool_version: vscode.version, bridge_version: BRIDGE_VERSION, session_token: null, listen: true, nonce }) + "\n");
  });
  s.on("data", (chunk) => {
    buffer += chunk;
    const lines = buffer.split("\n");
    buffer = lines.pop() ?? "";
    if (!trusted && buffer.length > HELLO_CHARS) {
      s.destroy();
      return;
    }
    for (const line of lines) {
      let message: any;
      try { message = JSON.parse(line); } catch { continue; }
      if (typeof message?.command === "string") {
        s.write(JSON.stringify(answer(message, trusted)) + "\n");
        continue;
      }
      // Lines without a command are the hub's answer to the handshake.
      const good = hmac(nonce);
      trusted = good !== "" && message?.result?.proof === good;
      const challenge = message?.result?.challenge;
      if (trusted && challenge) s.write(JSON.stringify({ id: "proof", ok: true, result: { proof: hmac(`addon:vscode:${challenge}`) }, error: null }) + "\n");
    }
  });
  s.on("error", () => {}); // "close" follows: Taricha isn't open
  s.on("close", () => {
    if (!stopped) retry = setTimeout(connect, RETRY_MS);
  });
}

module.exports = {
  activate(): void {
    stopped = false;
    connect();
  },
  deactivate(): void {
    stopped = true;
    if (retry) clearTimeout(retry);
    socket?.destroy();
  },
};
