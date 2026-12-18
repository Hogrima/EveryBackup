// Publishes release/ artifacts of the version in native/Cargo.toml as GitHub release v<version>.
// Refuses to run unless the active gh login is the repository owner, HEAD is pushed and the
// files' SHA-256 match their .sha256 files. Never replaces an existing release.
// GitHub keeps only the newest Rust installer: after publishing, older releases that carry a
// Rust setup are removed (their git tags stay, so any version can be rebuilt).
const {spawnSync} = require('node:child_process')
const fs = require('node:fs'), path = require('node:path'), crypto = require('node:crypto')
const REPO = 'Hogrima/EveryBackup', OWNER = REPO.split('/')[0]
const root = path.resolve(__dirname, '..')
const run = (cmd, args, opts = {}) => {
 const r = spawnSync(cmd, args, {cwd: root, encoding: 'utf8', shell: false, windowsHide: true, ...opts})
 if (r.error) throw r.error
 return {code: r.status ?? 1, out: (r.stdout || '').trim(), err: (r.stderr || '').trim()}
}
const fail = message => { console.error(`[release] ${message}`); process.exit(1) }

const version = /^version\s*=\s*"([^"]+)"/m.exec(fs.readFileSync(path.join(root, 'native/Cargo.toml'), 'utf8'))[1]
const tag = `v${version}`
const notes = path.join(root, `docs/release-notes/${tag}.md`)
if (!fs.existsSync(notes)) fail(`릴리스 노트가 없습니다: ${path.relative(root, notes)}`)

const files = [`EveryBackup-Rust-Setup-${version}-x64.exe`].flatMap(name => {
 const file = path.join(root, 'release', name), hashFile = file + '.sha256'
 if (!fs.existsSync(file) || !fs.existsSync(hashFile)) fail(`${name} 또는 .sha256이 없습니다. 먼저 npm run dist:win 을 실행하세요.`)
 const expected = fs.readFileSync(hashFile, 'utf8').trim().split(/\s+/)[0].toLowerCase()
 const actual = crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex')
 if (expected !== actual) fail(`${name}의 SHA-256이 .sha256과 다릅니다.`)
 return [file, hashFile]
})
files.push(path.join(root, 'scripts/install.ps1'))

const login = run('gh', ['api', 'user', '--jq', '.login'])
if (login.code !== 0) fail(`gh 로그인을 확인하지 못했습니다: ${login.err}`)
if (login.out !== OWNER) fail(`현재 gh 계정은 ${login.out}입니다. ${OWNER} 계정으로만 게시합니다: gh auth switch --user ${OWNER}`)

if (run('git', ['status', '--porcelain']).out) fail('커밋하지 않은 변경이 있습니다.')
const head = run('git', ['rev-parse', 'HEAD']).out
const upstream = run('git', ['rev-parse', '@{u}'])
if (upstream.code !== 0 || upstream.out !== head) fail('현재 커밋이 원격에 푸시되지 않았습니다. 먼저 git push 하세요.')

if (run('gh', ['release', 'view', tag, '--repo', REPO]).code === 0) fail(`${tag} 릴리스가 이미 있습니다. 덮어쓰지 않습니다.`)

const args = ['release', 'create', tag, ...files, '--repo', REPO, '--target', head,
 '--title', `에브리백업 ${version}`, '--notes-file', notes, '--latest']
if (process.argv.includes('--dry-run')) { console.log(['gh', ...args].join(' ')); process.exit(0) }
const created = run('gh', args, {stdio: 'inherit'})
if (created.code !== 0) process.exit(created.code)

const older = run('gh', ['api', `repos/${REPO}/releases?per_page=100`, '--jq',
 `.[] | select(.tag_name != "${tag}") | select([.assets[].name | test("^EveryBackup-Rust-Setup-")] | any) | .tag_name`])
if (older.code !== 0) fail(`이전 릴리스 목록을 읽지 못했습니다: ${older.err}`)
for (const old of older.out.split(/\r?\n/).filter(Boolean)) {
 const removed = run('gh', ['release', 'delete', old, '--repo', REPO, '--yes'])
 console.log(`[release] 이전 Rust 릴리스 ${old} ${removed.code === 0 ? '정리(태그 유지)' : '정리 실패: ' + removed.err}`)
}
