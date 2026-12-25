// What every test shares. Loaded in the page after its own scripts and before the test, so a test can use
// everything the page has: its functions, its lists and its elements.
const q = (selector) => document.querySelector(selector);
const qa = (selector) => [...document.querySelectorAll(selector)];
const results = [];

/** One check: its name, whether it's right, and what was there instead. */
function ok(name, right, seen = '') {
  results.push(right ? `PASS ${name}` : `FAIL ${name} [${typeof seen === 'string' ? seen : JSON.stringify(seen)}]`);
}

/** Runs the test and leaves its results in the page, where run.mjs reads them. */
async function test(run) {
  try {
    await run();
    results.push('END'); // without this line the test stopped halfway
  } catch (error) {
    results.push(`FAIL stopped: ${error?.stack || error}`);
  }
  document.body.replaceChildren(
    Object.assign(document.createElement('pre'), { id: 'result', textContent: [...results, ...errs].join('\n') }),
  );
}
