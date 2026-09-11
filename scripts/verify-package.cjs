const fs = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')
const asar = require('@electron/asar')
const root = path.resolve(__dirname, '..')
const archive = path.join(root, 'release', 'win-unpacked', 'resources', 'app.asar')
const hash = (data) => crypto.createHash('sha256').update(data).digest('hex')
const records = []
function walk(directory) {
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const file = path.join(directory, entry.name)
    if (entry.isDirectory()) walk(file)
    else {
      const relative = path.relative(root, file)
      const content = fs.readFileSync(file)
      const bundled = asar.extractFile(archive, relative)
      if (!content.equals(bundled)) throw new Error(`Package mismatch: ${relative}`)
      records.push({ file: relative.replaceAll('\\', '/'), sha256: hash(content) })
    }
  }
}
walk(path.join(root, 'out'))
const installer = path.join(root, 'release', 'EveryBackup-Setup-1.0.0-x64.exe')
const result = {
  version: '1.0.0',
  checkedAt: new Date().toISOString(),
  allCompiledFilesMatchAsar: true,
  files: records,
  installer: {
    name: path.basename(installer),
    bytes: fs.statSync(installer).size,
    sha256: hash(fs.readFileSync(installer))
  }
}
fs.writeFileSync(
  path.join(root, 'docs', 'release-manifest.json'),
  JSON.stringify(result, null, 2) + '\n'
)
fs.writeFileSync(installer + '.sha256', `${result.installer.sha256}  ${path.basename(installer)}\n`)
console.log(
  JSON.stringify(
    { allCompiledFilesMatchAsar: true, count: records.length, installer: result.installer },
    null,
    2
  )
)
