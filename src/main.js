import { Audio } from './engine/audio.js';
import { Input } from './engine/input.js';
import { Renderer } from './engine/renderer.js';
import { Game } from './game/game.js';
import { Hud, L, lang } from './ui/hud.js';

const $ = (id) => document.getElementById(id);
const canvas = $('view');
const renderer = new Renderer(canvas), input = new Input(canvas), audio = new Audio(), hud = new Hud();
let playing = false, game = boot(Game.load());

function boot(saved) {
  const g = new Game(renderer, input, audio, hud, saved);
  hud.bind(g);
  g.world.update(0, g.player.pos, 60);
  window.openheim = g; // handy for tinkering in the console
  return g;
}

function translate() {
  document.documentElement.lang = lang.i ? 'en' : 'ko';
  for (const e of document.querySelectorAll('[data-ko]')) e.textContent = lang.i ? e.dataset.en : e.dataset.ko;
  $('continue').textContent = Game.load() ? L(['이어하기', 'Continue']) : L(['시작하기', 'Start']);
  $('fresh').hidden = !Game.load();
}
function play() { playing = true; $('title').hidden = true; document.body.classList.add('playing'); audio.start(); input.lock(); }
function pause() { playing = false; $('title').hidden = false; document.body.classList.remove('playing'); game.save(); translate(); }

$('continue').onclick = play;
$('fresh').onclick = () => { if (confirm(L(['저장된 세계를 지우고 새로 시작할까요?', 'Erase the saved world and start over?']))) { Game.clear(); location.reload(); } };
$('lang').onclick = () => { lang.i = 1 - lang.i; hud.bind(game); translate(); };
$('quality').onclick = () => { renderer.quality = renderer.quality === 1 ? 0.6 : 1; $('quality').textContent = renderer.quality === 1 ? 'HD' : 'SD'; };
canvas.onclick = () => { if (playing && !hud.panelOpen && !input.locked) input.lock(); };
addEventListener('beforeunload', () => { if (playing && !game.player.dead) game.save(); });

const toggles = { Tab: () => hud.openPanel(), KeyI: () => hud.openPanel(), KeyM: () => hud.openMap() };
addEventListener('keydown', (e) => {
  if (!playing || e.repeat) return;
  if (hud.panelOpen && ['Tab', 'KeyI', 'KeyM', 'Escape', 'KeyE', 'KeyQ'].includes(e.code)) { hud.closeAll(); input.lock(); input.pressed.clear(); } else if (toggles[e.code] && !game.player.dead) toggles[e.code]();
});
// Escape releases the pointer lock before any key event reaches us, so treat a lost lock as "pause".
document.addEventListener('pointerlockchange', () => { if (!input.locked && playing && !hud.panelOpen) pause(); });

let last = performance.now(), frames = 0, fpsAt = last;
function frame(now) {
  const dt = Math.min(0.05, (now - last) / 1000);
  last = now;
  if (playing) game.update(dt); else game.idle(dt);
  game.draw(); hud.update(); input.endFrame();
  frames++;
  if (now - fpsAt > 1000) { $('fps').textContent = `${frames} fps · ${(renderer.stats.tris / 1000) | 0}k tris`; frames = 0; fpsAt = now; }
  requestAnimationFrame(frame);
}
translate();
requestAnimationFrame(frame);
