// Headless playtest driver: runs a scenario file against the real game in Chrome, no dependencies.
//   node tools/drive.mjs tests/playthrough.mjs [output-dir]
// A scenario exports default async ({eval, shot, wait, check}) => {}. Set CHROME to your browser binary if it is not found.
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const [scenario, outDir = '.playtest'] = process.argv.slice(2);
const chrome = [process.env.CHROME, 'C:/Program Files/Google/Chrome/Application/chrome.exe', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/usr/bin/google-chrome', '/usr/bin/chromium'].find((p) => p && existsSync(p));
if (!scenario || !chrome) { console.error(chrome ? 'usage: node tools/drive.mjs <scenario>' : 'Chrome not found; set CHROME'); process.exit(2); }

const port = 5199, profile = await mkdtemp(join(tmpdir(), 'openheim-'));
const server = spawn(process.execPath, ['tools/serve.mjs'], { env: { ...process.env, PORT: port }, stdio: 'ignore' });
const browser = spawn(chrome, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--window-size=1280,720', '--mute-audio', '--force_high_performance_gpu', '--no-first-run', '--lang=ko', 'about:blank'], { stdio: 'ignore' });
let failed = 0;
try {
  const portFile = join(profile, 'DevToolsActivePort');
  for (let i = 0; i < 100 && !existsSync(portFile); i++) await sleep(100);
  await sleep(300);
  const debugPort = (await readFile(portFile, 'utf8')).split('\n')[0];
  const target = (await (await fetch(`http://127.0.0.1:${debugPort}/json`)).json()).find((t) => t.type === 'page');
  const ws = new WebSocket(target.webSocketDebuggerUrl), pending = new Map();
  await new Promise((r) => { ws.onopen = r; });
  let id = 0;
  const send = (method, params = {}) => new Promise((ok, no) => { pending.set(++id, { ok, no }); ws.send(JSON.stringify({ id, method, params })); });
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.no(new Error(m.error.message)) : p.ok(m.result); }
    else if (m.method === 'Runtime.exceptionThrown') { failed++; console.log('PAGE ERROR', m.params.exceptionDetails.exception?.description); }
    else if (m.method === 'Runtime.consoleAPICalled' && ['error', 'warning'].includes(m.params.type)) console.log('console', m.params.args.map((a) => a.value).join(' '));
  };
  await send('Runtime.enable'); await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 720, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: `http://localhost:${port}/` });
  await mkdir(outDir, { recursive: true });
  const evaluate = async (fn, ...args) => {
    const r = await send('Runtime.evaluate', { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description);
    return r.result.value;
  };
  const shot = async (name) => { const { data } = await send('Page.captureScreenshot', { format: 'png' }); await writeFile(join(outDir, `${name}.png`), Buffer.from(data, 'base64')); };
  const check = (name, ok, detail = '') => { if (!ok) failed++; console.log(`${ok ? 'ok  ' : 'FAIL'} ${name} ${detail}`); };
  for (let i = 0; i < 60 && !(await evaluate(() => !!window.openheim)); i++) await sleep(250);
  await (await import(pathToFileURL(resolve(scenario)))).default({ eval: evaluate, shot, wait: sleep, check });
} catch (e) { failed++; console.error(e); } finally {
  browser.kill(); server.kill(); await sleep(500);
  await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }).catch(() => {});
}
console.log(failed ? `${failed} problem(s)` : 'playtest passed');
process.exit(failed ? 1 : 0);
