const { spawn } = require('node:child_process')
const path = require('node:path')
async function main() {
  const env = { ...process.env }
  delete env.ELECTRON_RUN_AS_NODE
  delete env.ELECTRON_RENDERER_URL
  let server
  if (process.argv.includes('--dev')) {
    const { createServer } = await import('vite')
    server = await createServer({
      configFile: path.resolve('vite.preview.config.ts'),
      server: { port: 5180, strictPort: true, host: '127.0.0.1' }
    })
    await server.listen()
    // Match electron-vite's URL exactly: no trailing slash, normalized by main before IPC checks.
    env.ELECTRON_RENDERER_URL = 'http://127.0.0.1:5180'
  }
  try {
    const code = await new Promise((resolve, reject) => {
      const child = spawn(require('electron'), [path.join(__dirname, 'smoke-electron.cjs')], {
        env,
        stdio: 'inherit',
        windowsHide: true
      })
      child.on('error', reject)
      child.on('exit', resolve)
    })
    process.exitCode = code ?? 1
  } finally {
    await server?.close()
  }
}
main().catch((error) => {
  console.error(error)
  process.exitCode = 1
})
