const fs=require('node:fs')
const path=require('node:path')
const {spawnSync}=require('node:child_process')
const root=path.resolve(__dirname,'..')
const env={...process.env}
function folders(p){return fs.existsSync(p)?fs.readdirSync(p,{withFileTypes:true}).filter(e=>e.isDirectory()).map(e=>path.join(p,e.name)):[]}
let cargo='cargo'
if(fs.existsSync(path.join(root,'.tools/cargo/bin/cargo.exe'))){env.CARGO_HOME=path.join(root,'.tools/cargo');env.RUSTUP_HOME=path.join(root,'.tools/rustup');cargo=path.join(env.CARGO_HOME,'bin/cargo.exe');env.PATH=path.join(env.CARGO_HOME,'bin')+path.delimiter+env.PATH}
const gcc=path.join(root,'.tools/w64/w64devkit/bin/gcc.exe')
if(fs.existsSync(gcc)){env.CC=gcc;env.AR=path.join(path.dirname(gcc),'ar.exe');env.CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=gcc;env.PATH=path.dirname(gcc)+path.delimiter+env.PATH}
for(const toolchain of folders(path.join(root,'.tools/rustup/toolchains'))){const lib=path.join(toolchain,'lib/rustlib/x86_64-pc-windows-gnu/lib/self-contained');if(fs.existsSync(path.join(lib,'libgcc_eh.a'))){env.LIBRARY_PATH=lib;break}}
const action=process.argv[2]||'test'
const args=action==='build'?['build','--release','--locked']:action==='lock'?['generate-lockfile','--offline']:action==='fmt'?['fmt','--all']:[action,'--locked']
const result=spawnSync(cargo,[...args,...process.argv.slice(3)],{env,cwd:root,stdio:'inherit',windowsHide:true})
if(result.error){console.error(result.error.message);process.exitCode=1}else{process.exitCode=result.status??1}
