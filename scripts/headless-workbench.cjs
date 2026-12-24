// Run the built React app in headless Edge with a real, isolated release daemon.
// Only the Tauri bridge is replaced. Nothing here opens a game file or a desktop UI.
const { chromium } = require('playwright-core')
const { spawn, execFileSync } = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')
const os = require('node:os')
const assert = require('node:assert/strict')

const delay = (ms) => new Promise((r) => setTimeout(r, ms))

function createSession(bin = 'target/release', mockPort) {
  fs.mkdirSync('.tools', { recursive: true })
  const dir = fs.mkdtempSync(path.resolve('.tools/workbench-qa-'))
  const log = path.join(dir, 'preview.log')
  const core = path.join(dir, 'campfire-core.exe')
  // Avoid locking the build output. The runner never uses a live client or game session.
  fs.copyFileSync(path.resolve(bin, 'campfire-core.exe'), core)
  fs.writeFileSync(log, '')
  const options = {
    windowsHide: true,
    encoding: 'utf8',
    env: {
      ...process.env,
      CAMPFIRE_DATA_DIR: dir,
      CAMPFIRE_POE2_LOG: log,
      CAMPFIRE_OVERLAY_PREVIEW: 'hidden',
      CAMPFIRE_UPDATES: 'off',
      ...(mockPort ? { CAMPFIRE_DEEPSEEK_TEST_PORT: String(mockPort) } : {}),
      TEMP: dir,
      TMP: dir,
    },
  }
  const call = (...args) => JSON.parse(execFileSync(core, args, { ...options, timeout: 5000 }))
  const status = () => call('--status')
  const dispatch = (action) => call('--send', JSON.stringify(action))
  function deepseek(operation, key = '') {
    assert(mockPort && (!key || key.startsWith('sk-test-')))
    return JSON.parse(execFileSync(core, ['--deepseek', operation], {
      ...options, input: key, timeout: 5000,
    }))
  }
  const write = (text) => {
    const kind = text.startsWith('Generating') ? 'DEBUG' : 'INFO'
    fs.appendFileSync(
      log,
      '2026/12/19 10:00:00 ' +
        Math.floor(os.uptime() * 1000) +
        ' c0de0000 [' + kind + ' Client 123] ' + text + '\r\n',
    )
  }
  function area(id, name, level = 10) {
    write('Generating level ' + level + ' area "' + id + '" with seed 0')
    write('[LOADING SCREEN] (' + name + ') Duration = 1.25 seconds')
  }

  const errors = []
  let daemon, browser
  async function start() {
    daemon = spawn(core, [], { ...options, stdio: 'ignore' })
    for (let i = 0; i < 100 && !fs.existsSync(path.join(dir, 'endpoint.json')); i++) {
      assert.equal(daemon.exitCode, null, 'Private daemon exited during startup')
      await delay(50)
    }
    assert.equal(status().sensing.status, 'watching')
  }
  async function open(viewport = { width: 1200, height: 800 }) {
    if (!browser) browser = await chromium.launch({ channel: 'msedge', headless: true })
    const page = await browser.newPage({ viewport })
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (msg) => {
      if (['warning', 'error'].includes(msg.type())) errors.push(msg.text())
    })
    page.setDefaultTimeout(5500)
    // The native window closes after a stop request. Ignore any last pending
    // status polls from the headless window once its daemon has shut down.
    let stopped
    await page.exposeFunction('bridge', (cmd, args) => {
      if (stopped) return stopped
      if (cmd === 'attach') return status()
      if (cmd === 'deepseek') return deepseek(args.operation, args.key)
      assert.equal(cmd, 'dispatch')
      const result = dispatch(args.action)
      if (args.action.type === 'stop') stopped = result
      return result
    })
    await page.addInitScript(() => {
      window.__TAURI_INTERNALS__ = { invoke: (cmd, args) => window.bridge(cmd, args) }
    })
    await page.route('**/*', (route) => {
      const u = new URL(route.request().url())
      if (u.hostname !== 'campfire.invalid') return route.abort()
      const file = path.join(process.cwd(), 'dist', u.pathname === '/' ? 'index.html' : u.pathname)
      if (!file.startsWith(path.resolve('dist') + path.sep)) return route.abort()
      return route.fulfill({ path: file })
    })
    await page.goto('http://campfire.invalid/')
    return page
  }
  async function close() {
    try {
      if (browser) await browser.close()
    } finally {
      if (daemon && daemon.exitCode === null) {
        try {
          call('--stop')
        } catch {
          daemon.kill()
        }
        for (let i = 0; i < 50 && daemon.exitCode === null; i++) await delay(60)
        assert.notEqual(daemon.exitCode, null, 'Private daemon did not exit')
      }
    }
  }
  return { start, open, close, area, write, status, dispatch, deepseek, errors, dir }
}

async function reveal(page, section) {
  const details = page.locator('details.' + section)
  if (!(await details.evaluate((el) => el.open))) await details.locator('summary').click()
}

module.exports = { createSession, delay, reveal }
