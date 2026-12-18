// Smoke-test the actual offline client without a live Gromi server.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const html = fs.readFileSync(path.join(__dirname, '../src/index.html'), 'utf8');
const script = new vm.Script(html.split('<script>')[1].split('</script>')[0]);

async function check(bridgeName) {
  const listeners = {}, input = {}, sent = [];
  const info = {
    app: 'bot', me: 'a',
    participants: ['a', 'b'].map(pubkey => ({ pubkey, name: pubkey, role: 'player' })),
  };
  const bridge = {
    on(name, fn) { listeners[name] = fn; },
    async call(method, params) {
      if (method === 'instance.info') return info;
      assert.equal(method, 'instance.send');
      assert.equal(params.to, info.app);
      sent.push(params.data);
    },
  };
  const element = () => ({
    style: {}, classList: { add() {}, toggle() {} },
    setAttribute() {}, append() {}, appendChild() {}, replaceChildren() {},
    addEventListener() {}, getContext() { return { fillRect() {} }; },
  });
  let draws = 0;
  const canvas = new Proxy({ globalAlpha: 1 }, {
    get(target, key) {
      if (key in target) return target[key];
      return (...args) => {
        if (key === 'drawImage') draws++;
        for (const value of args) {
          if (typeof value === 'number') assert.ok(Number.isFinite(value), String(key));
        }
      };
    },
  });
  const arena = {
    ...element(),
    getContext() { return canvas; },
    addEventListener(name, fn) { input[name] = fn; },
    getBoundingClientRect() { return { left: 5, top: 3, width: 756, height: 410 }; },
  };
  let retry;
  const context = vm.createContext({
    window: { [bridgeName]: bridge, addEventListener() {} },
    document: {
      body: element(), createElement: element,
      getElementById: id => id === 'arena' ? arena : element(),
    },
    Image: class {}, performance, requestAnimationFrame() {},
    setTimeout(fn) { retry = fn; }, clearTimeout() { retry = null; },
  });
  script.runInContext(context);
  const run = expr => vm.runInContext(expr, context);
  run('for (const sheet of Object.values(spriteAtlases)) Object.assign(sheet, { complete: true, naturalWidth: 1 })');
  const deliver = data => listeners['instance.message']({ from: 'bot', data });
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(sent.shift().t, 'hello');
  const state = {
    t: 'state', seq: 1, phase: 'playing', arena: 'Twin Citadels', turn: 'a',
    wizards: [{ key: 'a', x: 4, y: 5, hp: 24 }, { key: 'b', x: 6, y: 5, hp: 24 }],
    map: Array(11).fill('ggggggggggg'), elevations: Array.from({ length: 11 }, () => Array(11).fill(0)),
    reachable: [[5, 4, 2], [1, 6, 3]], targets: [{ key: 'b', fireball: null }],
    terrain: [{ x: 1, y: 6, owner_index: 1, kind: 'fire' }],
    cards: { hand: ['fireball', 'freeze', 'shield'] },
  };
  state.map[7] = 'gg#gggggggg';
  state.elevations[7][2] = 2;
  const raw = JSON.stringify(state);
  const part = (index, data, done) => deliver({ t: 'state_part', seq: 1, index, data, done });
  part(0, raw.slice(0, 60), false);
  part(2, raw.slice(60), true);
  assert.equal(run('state'), null);
  retry();
  assert.equal(sent.shift().t, 'hello');
  part(0, raw.slice(0, 60), false);
  part(1, raw.slice(60), true);
  assert.equal(retry, null);
  assert.equal(run('state.terrain[0].owner'), 'b');
  assert.equal(run('tileAt(5 + (756 - 320)/2, 3 + (90 + 224)/2).x'), 1);
  run('aimSpell = true');
  for (const height of [44, 0]) {
    input.pointerdown({ button: 0, clientX: 5 + (756 + 64)/2, clientY: 3 + (90 + 352 - height)/2 });
    const action = sent.shift();
    assert.equal(action.t, 'attack');
    assert.equal(action.target, 'b');
    retry();
    assert.equal(sent.shift().t, 'hello');
    deliver(state);
  }
  for (const spell of ['fireball', 'freeze', 'water', 'poison', 'lightning']) {
    const last = { k: 'terrain', by: 'b', x: 4, y: 5, spell, tiles: [[4, 5]],
      affected: [{ who: 'a', x: 4, y: 5, hp_before: 24, damage: 2 }] };
    deliver({ ...state, seq: run('state.seq') + 1, last });
    assert.equal(run('battleScene.target.key'), 'a');
    assert.equal(run('battleScene.spell'), spell);
    checkAnimation();
    assert.ok(draws > 0);
  }
  function checkAnimation() {
    draws = 0;
    run(`{
      const { pose, impact } = battleScene;
      for (let t = pose.born; t < impact + BATTLE_AFTERMATH_MS; t += 35) {
        drawBattleScene(t);
        for (const cast of casts) drawSpellEffect(cast, t);
      }
    }`);
  }
  for (const spell of ['fireball', 'freeze', 'arcane_blade', 'water', 'poison', 'lightning', 'shield']) {
    for (const fused of [false, true]) {
      const last = spell === 'shield' ? { k: 'shield', who: 'a', fused }
        : { k: 'attack', by: 'b', target: 'a', spell, fused, damage: 3, die: 16, hit_chance: 75 };
      deliver({ ...state, seq: run('state.seq') + 1, last });
      assert.equal(run('battleScene.spell'), spell);
      checkAnimation();
      assert.ok(draws > 0);
    }
  }
  for (const outcome of ['miss', 'block', 'down']) {
    const last = { k: 'attack', by: 'b', target: 'a', spell: 'freeze',
      damage: outcome === 'down' ? 24 : 0, hp_after: outcome === 'down' ? 0 : 24,
      blocked: outcome === 'block', die: 8, hit_chance: 60 };
    deliver({ ...state, seq: run('state.seq') + 1, last });
    checkAnimation();
    assert.equal(run('duelReaction(battleScene, battleScene.impact + 45)[0]'),
      { miss: 'walk', block: 'shield', down: 'fall' }[outcome]);
    assert.equal(run('duelReaction(battleScene, battleScene.impact + 1100)[0]'),
      outcome === 'down' ? 'fall' : 'idle');
  }
  console.log('Passed activity checks for ' + bridgeName);
}

check('gromi').then(() => check('discordia')).catch(err => {
  console.error(err);
  process.exitCode = 1;
});
