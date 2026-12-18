const fs = require('node:fs');
const path = require('node:path');

const root = path.join(__dirname, '..');
const bundle = path.join(root, 'src', 'index.html');
const original = fs.readFileSync(bundle, 'utf8');
const atlases = [
  'arena-backgrounds', 'arena-decor', 'dice-roll', 'wizard-actions', 'duel-bursts',
  'spell-projectiles', 'spell-terrain', 'spell-cinematics', 'spell-impact',
];

let html = original;
for (const name of atlases) {
  const file = path.join(root, 'art', 'animation-sprites', name + '.png');
  const data = fs.readFileSync(file).toString('base64');
  const entry = new RegExp('("' + name + '": loadSprite\\("data:image/png;base64,)[A-Za-z0-9+/=]+');
  if (!entry.test(html)) throw new Error('Missing embedded sprite atlas ' + name);
  html = html.replace(entry, (_, prefix) => prefix + data);
}

const size = Buffer.byteLength(html, 'utf8');
if (size > 2 * 1024 * 1024) throw new Error('Gromi HTML bundle exceeds 2 MiB: ' + size);
if (process.argv.includes('--check')) {
  if (html !== original) throw new Error('Embedded atlases differ from the PNG files');
} else {
  fs.writeFileSync(bundle, html);
}
console.log('Verified ' + atlases.length + ' sprite atlases in the ' + size + '-byte HTML bundle');
