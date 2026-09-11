import { copyFileStreaming } from '../../src/engine/filesystem'

async function main() {
  try {
    await copyFileStreaming(process.argv[2], process.argv[3], new AbortController().signal)
    console.error('Unexpected success overwriting an existing target')
    process.exitCode = 3
  } catch (error) {
    console.log(`CAUGHT: ${String(error)}`)
    process.exitCode = 0
  }
}
void main()
