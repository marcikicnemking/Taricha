// Tests the page of the app: node Backend/apps/desktop/tests/run.mjs [names of tests]
//
// Each test is the real page from ../ui in a browser without a window. Only the core behind it is a stand-in
// (folder core): it answers what the page asks for, so nothing on this computer is read, started or changed.
// Needs Node 20.11 or newer and Edge, Chrome or Chromium. 60 seconds in the page take a few seconds here,
// because the browser skips the waiting.
import { spawn } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { availableParallelism, tmpdir } from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const HERE = import.meta.dirname;

// For each test: the stand-ins in the order they build on each other, how wide the window is, and `cases` for a
// test that runs several times (core/<test>.js reads which one it is).
const TESTS = {
  basics: { core: ['core'], widths: [1400] },
  inside: { core: ['core', 'windows'], widths: [1400] },
  sizes: { core: ['core', 'windows'], widths: [1700] },
  'same-apps': { core: ['core', 'windows', 'same-apps'], widths: [1400], cases: ['on', 'off', 'old'] },
  'drag-in': { core: ['core', 'windows'], widths: [1700] },
  files: { core: ['core', 'windows'], widths: [1700] },
  edit: { core: ['core', 'windows'], widths: [1700] },
  scm: { core: ['core', 'windows'], widths: [1700] },
  help: { core: ['core', 'windows'], widths: [1700] },
  update: { core: ['core', 'windows'], widths: [1700] },
  agent: { core: ['core', 'windows'], widths: [1700] },
  formulas: { core: ['core', 'packs', 'formulas'], widths: [1400, 900] },
  'formulas-next': { core: ['core', 'packs', 'formulas'], widths: [1400, 900] },
  'formulas-line': { core: ['core', 'packs', 'formulas', 'formulas-line'], widths: [1400, 900] },
  connections: { core: ['core', 'packs', 'formulas', 'connections'], widths: [1400, 900] },
  exact: { core: ['core', 'packs', 'formulas', 'connections'], widths: [1400] },
  'find-size': { core: ['core', 'packs', 'formulas', 'connections', 'find-size'], widths: [1400, 900] },
  'own-formulas': { core: ['core', 'packs', 'formulas', 'connections', 'own-formulas'], widths: [1400, 900] },
};

/** The first browser found. */
function findBrowser() {
  const env = process.env;
  const places = {
    win32: [env['ProgramFiles(x86)'], env.ProgramFiles, env.LOCALAPPDATA].filter(Boolean).flatMap((folder) => [
      path.join(folder, 'Microsoft/Edge/Application/msedge.exe'),
      path.join(folder, 'Google/Chrome/Application/chrome.exe'),
    ]),
    darwin: ['Google Chrome', 'Microsoft Edge', 'Chromium'].map((app) => `/Applications/${app}.app/Contents/MacOS/${app}`),
  };
  const onPath = ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser', 'microsoft-edge'];
  const list = places[process.platform]
    ?? (env.PATH ?? '').split(':').flatMap((folder) => onPath.map((name) => path.join(folder, name)));
  return list.find((file) => existsSync(file));
}

/** A copy of the page with the stand-ins before its own scripts and the test after them. */
function makePage(folder, name, core) {
  cpSync(path.join(HERE, '../ui'), folder, { recursive: true });
  const index = path.join(folder, 'index.html');
  const load = (file, how = '') => `<script src="${pathToFileURL(path.join(HERE, file)).href}"${how}></script>`;
  const before = core.map((file) => load(`core/${file}.js`)).join('');
  const after = load('check.js', ' defer') + load(`${name}.js`, ' defer');
  const page = readFileSync(index, 'utf8');
  const first = page.indexOf('<script src=');
  const end = page.lastIndexOf('</body>');
  if (first < 0 || end < first) throw Error('index.html has no scripts, or no </body> after them');
  writeFileSync(index, page.slice(0, first) + before + page.slice(first, end) + after + page.slice(end));
  return pathToFileURL(index).href;
}

/** Runs one test and gives back the lines it left in the page. */
async function run(browser, { name, width, only, core }) {
  const folder = mkdtempSync(path.join(tmpdir(), 'taricha-page-'));
  try {
    const url = makePage(path.join(folder, 'ui'), name, core) + (only ? `?case=${only}` : '');
    const args = [
      // Without animations: a busy computer may not have drawn one yet when a test measures.
      '--headless=new', '--force-prefers-reduced-motion',
      '--disable-gpu', '--no-first-run', '--allow-file-access-from-files',
      `--user-data-dir=${path.join(folder, 'profile')}`,
      `--window-size=${width},900`, '--virtual-time-budget=60000', '--timeout=60000', '--dump-dom', url,
    ];
    const dom = await new Promise((done, fail) => {
      const child = spawn(browser, args, { stdio: ['ignore', 'pipe', 'ignore'], timeout: 180_000 });
      const parts = [];
      child.stdout.on('data', (part) => parts.push(part));
      child.on('error', fail);
      child.on('close', () => done(Buffer.concat(parts).toString()));
    });
    const text = /<pre id="result">([^]*?)<\/pre>/.exec(dom)?.[1] ?? '';
    return text.replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('&amp;', '&').split(/\r?\n/).filter(Boolean);
  } finally {
    // The browser may still hold a file for a moment after it closed. If it holds one for longer, the folder
    // stays among the temporary files: no reason to call the test wrong.
    try {
      rmSync(folder, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    } catch {}
  }
}

const wanted = process.argv.slice(2);
const unknown = wanted.filter((name) => !Object.hasOwn(TESTS, name));
const browser = findBrowser();
if (unknown.length || !browser) {
  console.error(unknown.length
    ? `No test called ${unknown.join(', ')}. There are: ${Object.keys(TESTS).join(', ')}`
    : 'These tests need Edge, Chrome or Chromium, and none was found.');
  process.exit(2);
}

const runs = (wanted.length ? wanted : Object.keys(TESTS)).flatMap((name) => {
  const { core, widths, cases = [''] } = TESTS[name];
  return widths.flatMap((width) => cases.map((only) => ({ name, core, width, only })));
});
let checks = 0;
let failed = 0;
const next = runs.values();
await Promise.all(Array.from({ length: Math.max(1, Math.min(4, availableParallelism() >> 1)) }, async () => {
  for (const one of next) {
    const lines = await run(browser, one);
    const passed = lines.filter((line) => line.startsWith('PASS ')).length;
    // What isn't a passed check is a mistake: a failed one, or an error the page didn't catch.
    const wrong = lines.filter((line) => !line.startsWith('PASS ') && line !== 'END');
    if (!lines.includes('END') && !wrong.length) wrong.push('FAIL the test never came to its end');
    checks += passed + wrong.length;
    failed += wrong.length;
    console.log(`${wrong.length ? 'FAIL' : 'ok  '} ${one.name} ${one.only || `${one.width} wide`}: ${passed} right`);
    for (const line of wrong) console.log(`     ${line}`);
  }
}));
console.log(failed ? `\n${failed} of ${checks} checks failed` : `\nAll ${checks} checks passed`);
process.exitCode = failed ? 1 : 0;
