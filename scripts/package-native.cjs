const {spawnSync} = require('node:child_process')
const fs = require('node:fs'), path = require('node:path'), crypto = require('node:crypto')
const {getMakeNsisPath} = require('app-builder-lib/out/toolsets/windows')
getMakeNsisPath().then(tool => {
 const result = spawnSync(tool.path, ['/V2', require('node:path').resolve('scripts/native-installer.nsi')], {env:{...process.env,...tool.env},stdio:'inherit',windowsHide:true})
 if(result.error) throw result.error
 process.exitCode=result.status ?? 1
 if(process.exitCode===0){
  const portable=path.resolve('release/EveryBackup-Rust-2.0.0-dev-x64.exe')
  fs.copyFileSync(path.resolve('target/release/everybackup-native.exe'),portable)
  for(const artifact of [portable,path.resolve('release/EveryBackup-Rust-Setup-2.0.0-dev-x64.exe')]){
   const digest=crypto.createHash('sha256').update(fs.readFileSync(artifact)).digest('hex')
   fs.writeFileSync(artifact+'.sha256',digest+'  '+path.basename(artifact)+'\n')
   console.log(JSON.stringify({file:artifact,bytes:fs.statSync(artifact).size,sha256:digest}))
  }
 }
}).catch(error=>{console.error(error);process.exitCode=1})

