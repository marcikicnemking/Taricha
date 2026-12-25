// The Formulas tab: the sheet, Send, Test, materials, graphs and skill packs. Then pasted keys and prompts.
test(async () => {
  await wait(600);
  M.tools.find(t => t.id === 'blender').connected = true;
  M.tools.find(t => t.id === 'blender').live = true;
  await studio.refresh();
  studio.setPanelTab('formulas');
  await wait(50);
  ok('pane shown', !q('#formulaPane').hidden && q('#logPane').hidden);
  ok('apps grouped', q('#formulaApp').querySelectorAll('optgroup').length === 4, q('#formulaApp').innerHTML);
  q('#formulaExample').click();
  await wait(400);
  ok(
    'results',
    q('.formula-table tbody').rows.length === 2 && q('.is-err') !== null,
    q('#formulaRows').innerHTML
  );
  ok('mistake stops send', q('#formulaSend').disabled && q('#formulaFile').disabled);
  M.bad = false;
  q('#formulaSheet').dispatchEvent(new Event('input'));
  await wait(400);
  ok('send ready', !q('#formulaSend').disabled && q('#formulaSend').textContent === 'Send to Blender');
  q('#formulaSend').click();
  await wait(1300);
  ok('sent', calls.some(c => c[0] === 'formulas_send'));
  ok(
    'follows',
    q('#formulaSend').textContent.startsWith('Stop') &&
    q('#formulaRows').textContent.includes('the same') &&
    q('#formulaRows').textContent.includes('300 mm'),
    q('#formulaRows').textContent
  );
  M.back = 'arm_length = 750 mm\n';
  await wait(1100);
  ok('comes back', q('#formulaSheet').value === 'arm_length = 750 mm\n', q('#formulaSheet').value);
  M.back = null;
  const n = calls.filter(c => c[0] === 'formulas_send').length;
  q('#formulaSheet').value = 'arm_length = 100 mm\n';
  q('#formulaSheet').dispatchEvent(new Event('input'));
  await wait(500);
  ok(
    'edit goes out',
    calls.filter(c => c[0] === 'formulas_send').length === n + 1 &&
    q('#formulaSheet').value === 'arm_length = 100 mm\n'
  );
  M.gone = true;
  await wait(1200);
  ok(
    'app closed',
    q('#formulaSend').textContent === 'Send to Blender' && q('#formulaSays').textContent.includes('gone'),
    q('#formulaSays').textContent
  );
  q('#formulaMeasure').click();
  await wait(400);
  ok(
    'measure adds',
    q('#formulaSheet').value === 'arm_length = 100 mm\npart_volume = 8 mm^3\n',
    q('#formulaSheet').value
  );
  q('#formulaMeasure').click();
  await wait(400);
  ok('measure replaces', q('#formulaSheet').value.split('part_volume').length === 2);
  document.dispatchEvent(new CustomEvent('studio:file', { detail: { name: 'a.py', path: '/A/a.py', size: 1 } }));
  q('#formulaTake').click();
  await wait(400);
  ok(
    'take',
    q('#formulaSheet').value.includes('reach = 2') && q('#formulaSays').textContent.includes('1 added'),
    q('#formulaSays').textContent
  );
  q('#formulaApp').value = 'octave';
  q('#formulaApp').dispatchEvent(new Event('change'));
  ok('no send for octave', q('#formulaSend').hidden && !q('#formulaTest').hidden);
  q('#formulaTest').click();
  await wait(100);
  ok('test', q('#formulaSays').textContent.includes('different'), q('#formulaSays').textContent);
  document.dispatchEvent(new CustomEvent('studio:file', { detail: { name: 'r.csv', path: '/A/r.csv', size: 1 } }));
  await wait(50);
  const g = qa('.file-actions .button').find(b => b.textContent === 'Show graph');
  g.click();
  await wait(100);
  ok(
    'graph',
    q('.graph-line').getAttribute('d').split('L').length === 61 &&
    q('.graph-says').textContent.startsWith('Largest bend'),
    q('#outputBody').innerHTML.slice(0, 300)
  );
  q('.graph-svg').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight' }));
  ok('graph keys', q('.graph-says').textContent.startsWith('time (s) 0'), q('.graph-says').textContent);
  /* skill packs */
  const pr = () => JSON.parse(localStorage.getItem('studio.prefs')), P = pr();
  const F = q('#packForm'), sh = q('#formulaSheet');
  const fld = l => [...F.querySelectorAll('label')].find(x => x.firstChild.textContent === l).querySelector('input,select');
  const pick = async (id) => {
    q('#packPick').value = id;
    q('#packPick').dispatchEvent(new Event('change'));
    await wait(50);
  };
  const set = async (l, v) => {
    const i = fld(l);
    i.focus();
    i.value = v;
    i.dispatchEvent(new Event('change', { bubbles: true }));
    await wait(50);
    return i;
  };
  const add = async () => { q('#packAdd').click(); await wait(400); };
  const sheet = async (v) => { sh.value = v; sh.dispatchEvent(new Event('input')); await wait(400); };
  const L = n => sh.value.split('\n').filter(l => l.startsWith(n + ' ='));
  const says = () => q('#formulaSays').textContent;
  const shown = e => e.getClientRects().length > 0;
  const wide = () => [
    document.documentElement,
    document.body,
    q('#logPanel'),
    q('#formulaPane'),
    F,
    ...document.querySelectorAll('.formula-bar')
  ].filter(e => e.clientWidth && e.scrollWidth > e.clientWidth + 1).map(e => `${e.id || e.className || e.tagName} ${e.scrollWidth}>${e.clientWidth}`);
  const bridges = () => qa('[id*=ield],[id*=ools],[id*=ridge]').filter(e => !e.closest('#logPanel')).map(e => e.id + (e.value || '') + e.innerHTML).join('|');
  studio.setPanelTab('formulas');
  M.gone = false;
  M.bad = false;
  await wait(100);
  ok(
    'packs off at first',
    q('#packPick').value === '' && q('#packPick').selectedOptions[0].textContent === 'None' && !pr().pack
  );
  ok('off: no note', studio.packNote() === '' && studio.packName() === '');
  ok(
    'off: form hidden',
    !shown(F) && !shown(q('#packAdd')) && q('#packAbout').textContent.startsWith('Off.')
  );
  ok('17 packs and None', q('#packPick').options.length === 18, q('#packPick').options.length);
  const mg = [...q('#formulaMaterial').querySelectorAll('optgroup')];
  ok(
    'materials grouped',
    mg.length === new Set(MATS.map(m => m.kind)).size &&
    q('#formulaMaterial').options.length === MATS.length &&
    MATS.length > 100 &&
    mg.every(g => g.label && g.children.length) &&
    q('#formulaMaterial').value === 'steel',
    mg.length + ' ' + MATS.length
  );
  await sheet('mine = 3 mm\n');
  const b0 = bridges(), d0 = state.discipline;
  ok('bridge list is compared', b0.length > 500, b0.length);
  await pick('structural');
  ok('form shown', shown(F) && shown(q('#packAdd')) && F.querySelectorAll('label').length === 7, F.innerHTML);
  ok('about', q('#packAbout').textContent === 'A beam on two supports with an even load.');
  ok(
    'bridges and field unchanged',
    bridges() === b0 && state.discipline === d0 && pr().discipline === P.discipline
  );
  ok('picking leaves the sheet', sh.value === 'mine = 3 mm\n', sh.value);
  ok('pack kept', pr().pack === 'structural');
  ok('defaults', fld('Span').value === '6' && fld('Material').value === 'steel');
  ok('pack material grouped', fld('Material').querySelectorAll('optgroup').length === mg.length);
  ok(
    'note',
    studio.packNote().includes('"Structural Engineering"') &&
    studio.packNote().includes('Span 6 m;') &&
    studio.packNote().includes('licensed engineer'),
    studio.packNote()
  );
  ok('prompt has the note', systemPrompt([]).includes(studio.packNote()));
  q('#formulaPane').scrollTop = 0;
  await add();
  {
    const r = q('#formulaSays').getBoundingClientRect(), p = q('#formulaPane').getBoundingClientRect();
    ok(
      'what was done is in sight',
      r.top >= p.top - 1 && r.bottom <= p.bottom + 1 && document.documentElement.scrollTop === 0,
      `${r.top}-${r.bottom} in ${p.top}-${p.bottom}`
    );
  }
  ok(
    'lines put in',
    L('span')[0] === 'span = 6 m' &&
    L('mine').length === 1 &&
    L('beam_stress').length === 1 &&
    says().includes('13 lines'),
    says() + sh.value
  );
  await add();
  ok('again: nothing new', says().includes('already') && L('span').length === 1, says());
  let i = await set('Span', '8');
  ok('focus stays', document.activeElement === i && i.isConnected);
  ok('value kept', pr().packValues.structural.span === '8');
  ok('note follows', studio.packNote().includes('Span 8 m;'));
  ok('setting alone leaves the sheet', L('span')[0] === 'span = 6 m');
  i = await set('Material', 'oak');
  ok('focus stays on a list', document.activeElement === i && i.value === 'oak');
  await sheet(sh.value.replace('beam_width = 100 mm', 'beam_width = 140 mm'));
  await set('Beam width, solid', '120');
  await add();
  ok('used in pack_lines', calls.filter(c => c[0] === 'pack_lines').pop()[1].values.span === '8');
  ok(
    'own lines replaced',
    L('span').join() === 'span = 8 m' &&
    L('beam_weight')[0].includes('oak.density') &&
    !sh.value.includes('steel.'),
    sh.value
  );
  ok(
    'edited line stays',
    L('beam_width').join() === 'beam_width = 140 mm' && L('mine').length === 1 && says().includes('1 left'),
    says()
  );
  await set('Span', '9');
  await add();
  ok(
    'edited line stays again',
    L('beam_width').join() === 'beam_width = 140 mm' && L('span').join() === 'span = 9 m',
    sh.value
  );
  i = await set('Span', '');
  ok('empty goes back to the default', i.value === '6' && pr().packValues.structural.span === '6');
  await set('Span', '2,5');
  ok('comma has its unit', studio.packNote().includes('Span 2,5 m;'));
  await set('Span', '8 ft');
  ok('own unit not doubled', studio.packNote().includes('Span 8 ft;'));
  M.packFail = true;
  const s0 = sh.value;
  await add();
  ok(
    'failure is said',
    q('#formulaSays').classList.contains('is-err') && says().includes('any more') && sh.value === s0,
    says()
  );
  M.packFail = false;
  await pick('mechanical');
  ok('other pack', F.querySelectorAll('label').length === 5 && says() === '' && bridges() === b0);
  await sheet(sh.value + '\nshaft_safety = 1.5\n');
  await add();
  ok('line of another pack stays', L('shaft_safety').join() === 'shaft_safety = 1.5', sh.value);
  ok(
    'says so without blaming the user',
    says().includes('1 left') && !says().includes('as you wrote'),
    says()
  );
  await pick('structural');
  ok('settings come back', fld('Span').value === '8 ft' && fld('Material').value === 'oak');
  const over = [];
  for (const p of PACKS) {
    await pick(p.id);
    over.push(...wide().map(w => p.id + ' ' + w));
    for (const e of F.querySelectorAll('input,select')) {
      const r = e.getBoundingClientRect(), c = e.closest('label').getBoundingClientRect();
      if (r.right > c.right + 1 || r.width < 50 || r.height < 24)
        over.push(p.id + ' ' + e.closest('label').textContent.slice(0, 20) + ' ' + r.width + 'x' + r.height);
    }
    const tops = {};
    for (const l of F.children) {
      const t = Math.round(l.getBoundingClientRect().top);
      (tops[t] ||= new Set()).add(Math.round(l.querySelector('input,select').getBoundingClientRect().top));
    }
    if (Object.values(tops).some(s => s.size > 1))
      over.push(p.id + ' uneven');
  }
  ok('no overflow, inputs aligned, at ' + innerWidth, !over.length, over.join('\n'));
  await pick('structural');
  ok(
    'sheet usable',
    sh.getBoundingClientRect().height >= 80 && getComputedStyle(q('#formulaPane')).overflowY === 'auto',
    sh.getBoundingClientRect().height
  );
  sh.scrollIntoView({ block: 'nearest' });
  {
    const r = sh.getBoundingClientRect(), p = q('#formulaPane').getBoundingClientRect();
    ok(
      'sheet can be scrolled to',
      r.top >= p.top - 1 && r.bottom <= p.bottom + 1,
      `${r.top}-${r.bottom} in ${p.top}-${p.bottom}`
    );
  }
  const s1 = sh.value;
  await pick('');
  ok(
    'None hides the form',
    !shown(F) && !shown(q('#packAdd')) && studio.packNote() === '' && pr().pack === ''
  );
  ok('None leaves the sheet', sh.value === s1);
  /* a pasted key, and prompts of plugins */
  {
    const was = answerTo;
    answerTo = (c, a) => c === 'list_models' ? ['m1'] : was(c, a);
    const sent = () => calls.filter(c => c[0] === 'list_models').map(c => c[1]);
    const key = async (v) => {
      const n = sent().length;
      els.aiApiKey.value = v;
      els.aiApiKey.dispatchEvent(new Event('input'));
      await wait(700);
      return sent().slice(n);
    };
    const hint = () => els.keyHint.textContent,
      by = async (id) => {
        els.aiProvider.value = id;
        els.aiProvider.dispatchEvent(new Event('change'));
        await wait(20);
      };
    let got = await key('sk-0123456789abcdef');
    ok(
      'saved provider: sk- is not sent',
      !got.length && els.aiProvider.value === 'openai',
      JSON.stringify(got)
    );
    ok('says to click', hint().includes('OpenAI') && hint().includes('Load models'), hint());
    await by('deepseek');
    got = await key('sk-0123456789abcdef');
    ok(
      'picked provider: sk- is not sent',
      !got.length && els.aiProvider.value === 'deepseek' && hint().includes('DeepSeek'),
      JSON.stringify(got) + hint()
    );
    els.loadModels.click();
    await wait(50);
    ok(
      'a click sends it there',
      sent().at(-1).provider === 'deepseek' &&
      sent().at(-1).base_url === 'https://api.deepseek.com/v1' &&
      hint().startsWith('1 model '),
      hint()
    );
    pickedByHand = false;
    got = await key('sk-0123456789abcdef');
    ok(
      'first time: sk- is not sent either',
      !got.length && els.aiProvider.value === 'openai',
      JSON.stringify(got)
    );
    await by('mistral');
    got = await key('abcdefghijklmnopqrstuvwx');
    ok('unknown beginning is not sent', !got.length && hint().includes('Mistral'), JSON.stringify(got));
    got = await key('sk-ant-0123456789');
    ok(
      'a sure one is sent by itself',
      got.length === 1 &&
      got[0].provider === 'anthropic' &&
      got[0].base_url === 'https://api.anthropic.com/v1',
      JSON.stringify(got)
    );
    got = await key('sk-proj-0123456789');
    ok(
      'sk-proj- is sure',
      got.length === 1 && got[0].provider === 'openai' && got[0].base_url === 'https://api.openai.com/v1',
      JSON.stringify(got)
    );
    els.aiBaseUrl.value = 'https://other.example/v1';
    got = await key('sk-proj-01234567890');
    ok(
      'not to an address of the user\'s own',
      !got.length && hint().includes('Load models'),
      JSON.stringify(got)
    );
    els.aiApiKey.value = '';
    M.items.push(
      {
        id: 'pp',
        name: 'Review',
        kind: 'prompt',
        description: '',
        source: 'Plugins',
        plugin: 'Plug',
        size: 10
      },
      {
        id: 'pj',
        name: 'Folder one',
        kind: 'prompt',
        description: '',
        source: 'VS Code',
        scope: 'project',
        size: 10
      }
    );
    q('#aiCustomize').click();
    q('#customRefresh').click();
    await wait(200);
    const type = v => {
      els.aiInput.value = v;
      els.aiInput.dispatchEvent(new Event('input'));
      return qa('#slashList .slash').map(e => e.textContent).join();
    };
    ok('a plugin that is off runs nothing', await studio.expandPrompt('/review it') === null);
    ok('says where to turn it on', document.body.textContent.includes('/review belongs to the plugin Plug'));
    ok('and is not offered', type('/') === '/fix-it,/folder-one', type('/'));
    ok(
      'own and folder prompts run',
      (await studio.expandPrompt('/fix-it now')).text === 'BODY p1\n\nnow' &&
      (await studio.expandPrompt('/folder-one')).text === 'BODY pj'
    );
    q('#customKinds [data-kind=plugin]').click();
    const box = () => q('.plugin-card input');
    ok('a plugin with prompts only can be turned on', box() && !box().disabled && !box().checked);
    box().click();
    await wait(20);
    ok('then it runs', box().checked && (await studio.expandPrompt('/review it'))?.text === 'BODY pp\n\nit');
    ok('and is offered', type('/rev') === '/review', type('/rev'));
    ok('kept', pr().customOn.includes('pp'));
    ok('not sent as a rule', !(await studio.customContext()).system.includes('BODY pp'));
    box().click();
    await wait(20);
    ok('off again', await studio.expandPrompt('/review it') === null && !pr().customOn.includes('pp'));
    type('');
  }
});
