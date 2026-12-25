// Help, Check for updates: asks only on a click, and says what it found.
test(async () => {
  let asked = 0, opened = 0, say = { version: '0.1.0', newest: '0.2.0', newer: true };
  H.update_check = () => {
    asked++;
    if (say instanceof Error)
      throw say;
    return say;
  };
  H.update_page = () => { opened++; };
  const go = async () => {
    qa('.menu-button').find(x => x.textContent === 'Help').click();
    qa('.menu:not([hidden]) .menu-item').find(x => x.textContent.includes('Check for updates')).click();
    await wait(100);
  };
  const d = $('updateDialog'), t = () => $('updateSays').textContent, g = $('updateGet');
  await wait(1200);
  ok('never asks by itself', asked === 0);
  await go();
  ok('newer: says so', d.open && !g.hidden && t() === 'Version 0.2.0 is out. You have 0.1.0.', t());
  g.click();
  await wait(50);
  ok('opens the page, closes', opened === 1 && !d.open);
  say = { version: '0.2.0', newest: '0.2.0', newer: false };
  await go();
  ok('newest', g.hidden && t() === 'You have the newest version, 0.2.0.', t());
  d.close();
  say = { version: '0.1.0', newest: null, newer: false };
  await go();
  ok('not published', g.hidden && t().includes('No version has been published yet'), t());
  d.close();
  say = new Error("Couldn't reach GitHub. Are you online?");
  await go();
  ok('offline', g.hidden && t().startsWith("Couldn't reach"), t());
  d.close();
});
