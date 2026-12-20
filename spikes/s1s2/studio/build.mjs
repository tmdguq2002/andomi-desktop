// rhwp-studio 오프라인 번들을 고정된 버전으로 빌드해 ui/studio, ui/editor에 넣는다.
// 사용: node build.mjs <rhwp v0.9.2 체크아웃> [ui 폴더]
// 결과물은 저장소에 넣지 않는다(.gitignore). CI(windows-build.yml)가 매번 만든다.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const lock = JSON.parse(readFileSync(join(here, 'studio.lock.json'), 'utf8'));
const src = resolve(process.argv[2] ?? '');
const ui = resolve(process.argv[3] ?? join(here, '..', 'ui'));
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm';
const run = (cmd, args, opts = {}) =>
  execFileSync(cmd, args, { stdio: ['ignore', 'pipe', 'inherit'], shell: cmd === "npm.cmd", ...opts });
const sha256 = (path) => createHash('sha256').update(readFileSync(path)).digest('hex');
const fail = (what) => { throw new Error(`studio build: ${what}`); };

if (!existsSync(join(src, 'rhwp-studio', 'build-desktop.mjs'))) fail('rhwp 체크아웃 경로가 아닙니다');
const head = run('git', ['-C', src, 'rev-parse', 'HEAD']).toString().trim();
if (head !== lock.commit) fail(`커밋 ${head}는 고정값 ${lock.commit}와 다릅니다`);

for (const dir of ['studio', 'editor']) {
  if (existsSync(join(ui, dir))) fail(`이미 존재하는 출력 폴더: ${join(ui,dir)}. 빈 출력 경로를 지정하세요.`);
}
const work = mkdtempSync(join(tmpdir(), 'andomi-studio-'));
try {
  // 1. wasm: npm @rhwp/core를 무결성 값과 해시로 확인한다.
  const packed = JSON.parse(run(npm, ['pack', lock.core.package, '--json'], {cwd:work}).toString());
  if (packed[0].integrity !== lock.core.integrity) fail(`${lock.core.package} 무결성 불일치`);
  run('tar', ['-xzf', join(work, packed[0].filename), '-C', work]);
  const pkg = join(src, 'pkg');
  mkdirSync(pkg, { recursive: true });
  for (const name of ['rhwp.js', 'rhwp_bg.wasm', 'rhwp.d.ts', 'rhwp_bg.wasm.d.ts']) {
    cpSync(join(work, 'package', name), join(pkg, name));
  }
  if (sha256(join(pkg, 'rhwp_bg.wasm')) !== lock.core.wasmSha256) fail('wasm 해시 불일치');

  // 2. Studio: lock 파일 그대로 설치하고 AI·hwpctrl 없이 빌드한다(외부 웹 글꼴은 데스크톱 빌드가 끈다).
  run(npm, ['ci', '--ignore-scripts', '--no-audit', '--no-fund'], { cwd: join(src, 'rhwp-studio'), stdio: 'inherit' });
  const out = join(work, 'bundle');
  run(process.execPath, [join(src, 'rhwp-studio', 'build-desktop.mjs'), out], {
    cwd: join(src, 'rhwp-studio'),
    stdio: 'inherit',
    env: { ...process.env, RHWP_WITHOUT_AI: '1', RHWP_WITHOUT_HWPCTRL: '1' },
  });
  const bundle = JSON.parse(readFileSync(join(out, 'bundle.json'), 'utf8'));
  if (bundle.wasmSha256 !== lock.core.wasmSha256) fail('번들 wasm 해시 불일치');

  // 3. 정리: 라이선스가 따로 검토돼야 하는 글꼴과 예제 문서를 뺀다.
  const studio = join(out, 'studio');
  const include = path => {
    const [dir, file] = relative(studio, path).split(sep);
    if (lock.dropDirs.includes(dir)) return false;
    return dir !== 'fonts' || !file || !lock.dropFonts.some(prefix => file.startsWith(prefix));
  };
  for (const name of readdirSync(join(studio, 'assets'))) {
    if (/ai-|anthropic|openai|gemini|hwpctrl/i.test(name)) fail(`빠져야 할 청크가 남았습니다: ${name}`);
  }

  // 4. 설치: ui/studio(편집기), ui/editor(호스트 SDK), 라이선스와 고정값 기록.
  cpSync(studio, join(ui, 'studio'), { recursive: true, filter:include });
  cpSync(join(out, 'LICENSE'), join(ui, 'studio', 'LICENSE'));
  cpSync(join(out, 'THIRD_PARTY_LICENSES.md'), join(ui, 'studio', 'THIRD_PARTY_LICENSES.md'));
  mkdirSync(join(ui, 'editor'));
  for (const name of ['index.js', 'transport.js', 'document-agent-contract.js', 'password-save-contract.js', 'LICENSE']) {
    cpSync(join(src, 'npm', 'editor', name), join(ui, 'editor', name));
  }
  const size = (dir) => readdirSync(dir, { recursive: true })
    .map((name) => statSync(join(dir, name))).filter((s) => s.isFile()).reduce((a, s) => a + s.size, 0);
  writeFileSync(join(ui, 'studio', 'studio.json'), JSON.stringify({
    tag: lock.tag, commit: lock.commit, wasm: bundle.wasm.replace(/^studio\//, ''), wasmSha256: bundle.wasmSha256,
  }, null, 2) + '\n');
  console.log(`studio ${lock.tag} → ${join(ui, 'studio')} (${(size(join(ui, 'studio')) / 1048576).toFixed(1)} MB)`);
} finally {
  rmSync(work, { recursive: true, force: true });
}
