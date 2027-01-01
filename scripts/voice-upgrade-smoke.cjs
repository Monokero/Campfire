// node scripts/voice-upgrade-smoke.cjs <old-preview-folder> <new-preview-folder> [--with-pack]
// Stages both launchers under one synthetic user. No GUI or microphone is opened.
const assert = require('node:assert/strict')
const { createHash } = require('node:crypto')
const { spawn, spawnSync } = require('node:child_process')
const { once } = require('node:events')
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { setTimeout: delay } = require('node:timers/promises')

const [, , previous, next, option] = process.argv
assert(process.platform === 'win32' && previous && next && (!option || option === '--with-pack'))
const withPack = option === '--with-pack'
const scratch = path.resolve(__dirname, '..', '.tools')
fs.mkdirSync(scratch, { recursive: true })
const root = fs.mkdtempSync(path.join(scratch, 'voice-upgrade-'))
const data = path.join(root, '测试用户', 'Campfire', 'v1')
const app = path.join(data, 'app-preview')
const exe = path.join(app, 'campfire-core.exe')
const endpoint = path.join(data, 'endpoint.json')
const pack = path.join(data, 'voice-pack')
const inputs = ['model.int8.onnx', 'tokens.txt', 'onnxruntime.dll',
  'sherpa-onnx-c-api.dll', 'onnxruntime_providers_shared.dll']
const options = {
  windowsHide: true, cwd: root, stdio: 'ignore',
  env: {
    ...process.env,
    LOCALAPPDATA: root, APPDATA: root, TEMP: root, TMP: root,
    CAMPFIRE_DATA_DIR: data, CAMPFIRE_POE2_LOG: 'off',
    CAMPFIRE_OVERLAY_PREVIEW: 'hidden', CAMPFIRE_UPDATES: 'off',
  },
}

function digest(file) {
  const hash = createHash('sha256')
  const fd = fs.openSync(file, 'r')
  const buf = Buffer.allocUnsafe(1024 * 1024)
  try {
    for (let n; (n = fs.readSync(fd, buf));) hash.update(buf.subarray(0, n))
    return hash.digest('hex')
  } finally { fs.closeSync(fd) }
}
function image(dir) {
  return ['campfire.exe', 'campfire-core.exe'].map(n => digest(path.join(dir, n)))
}
function packState() {
  return fs.readdirSync(pack).sort().map(n => {
    const file = path.join(pack, n)
    return [n, digest(file), fs.statSync(file).mtimeMs]
  })
}
function install(dir, expected = 0) {
  const launch = spawnSync(path.resolve(dir, 'campfire.exe'), ['--install-only'], { ...options, timeout: 15000 })
  assert.ifError(launch.error)
  assert.equal(launch.status, expected, 'silent installer exit code')
}
async function voiceStatus() {
  const { port, token } = JSON.parse(fs.readFileSync(endpoint))
  const state = spawnSync(exe, ['--status'], { ...options, stdio: 'pipe', timeout: 5000 })
  assert.equal(state.status, 0)
  const s = JSON.parse(state.stdout)
  const scope = [s.session, s.campaign.profile, s.campaign.revision, s.chat.revision].join(':')
  const socket = net.connect(port, '127.0.0.1')
  socket.setTimeout(5000, () => socket.destroy(new Error('voice status timeout')))
  socket.write(JSON.stringify({token, scope, voice: {type:'status'}}) + '\n')
  const parts = []
  for await (const part of socket) parts.push(part)
  const v = JSON.parse(Buffer.concat(parts))
  assert.equal(v.enabled, false)
  assert.equal(v.commands, false)
  assert.equal(v.phase, 'off')
  assert.equal(v.installed, withPack)
}
async function withDaemon(check) {
  const child = spawn(exe, [], options)
  const closed = once(child, 'close')
  try {
    for (let i = 0; i < 100 && !fs.existsSync(endpoint); i++) {
      assert.equal(child.exitCode, null)
      await delay(80)
    }
    assert(fs.existsSync(endpoint))
    await voiceStatus()
    await check()
    assert.equal(child.exitCode, null)
  } finally {
    if (child.exitCode === null && fs.existsSync(endpoint)) {
      const stop = spawnSync(exe, ['--stop'], { ...options, timeout: 5000 })
      assert.equal(stop.status, 0)
    }
    const [code] = await closed
    assert.equal(code, 0)
    assert(!fs.existsSync(endpoint))
  }
}
async function run() {
  fs.mkdirSync(pack, { recursive: true })
  const oldNotice = path.join(scratch, 'voice', 'voice-pack', 'VOICE.md')
  const notice = withPack && fs.existsSync(oldNotice)
    ? oldNotice : path.resolve(__dirname, '../crates/core/src/voice_input/VOICE.md')
  fs.copyFileSync(notice, path.join(pack, 'VOICE.md'))
  if (withPack) for (const name of inputs) {
    fs.copyFileSync(path.join(scratch, 'voice', 'voice-pack', name), path.join(pack, name))
  }
  const before = packState()
  const a = image(previous), b = image(next)
  assert.notDeepEqual(a, b, 'pass two different preview packages')
  install(previous)
  assert.deepEqual(image(app), a)
  assert(!fs.existsSync(endpoint))
  await withDaemon(async () => {
    install(next, 1)
    assert.deepEqual(image(app), a)
    await voiceStatus()
  })
  console.log('PASS running old preview blocks replacement and remains available')
  install(next)
  assert(!fs.existsSync(endpoint))
  assert.deepEqual(image(app), b)
  install(previous)
  assert.deepEqual(image(app), b)
  assert.deepEqual(packState(), before)
  await withDaemon(async () => {
    await delay(1100)
    await voiceStatus()
  })
  assert.deepEqual(packState(), before)
  console.log('PASS upgrade, downgrade rejected, unchanged pack files:', before.length, 'voice off')
  if (withPack) for (const name of inputs) fs.unlinkSync(path.join(pack, name))
}

run().catch(e => { console.error(e); process.exitCode = 1 })
