// node scripts/smoke.cjs target/release [--headless]
// Default: native Tauri/WebView2. Headless: the same interaction sequence in Edge.
const { createSession, reveal } = require('./headless-workbench.cjs')
const { chromium } = require('playwright-core')
const { spawn, spawnSync } = require('node:child_process')
const fs = require('fs'),
  path = require('path'),
  assert = require('node:assert/strict')
const exe = path.resolve(process.argv[2] || 'target/release')
const qa = process.argv.includes('--headless') ? createSession(exe) : null
fs.mkdirSync('.tools', { recursive: true })
const dir = qa?.dir ?? fs.mkdtempSync(path.resolve('.tools/qa-'))
const env = {
  ...process.env,
  CAMPFIRE_DATA_DIR: dir,
  CAMPFIRE_POE2_LOG: 'off',
  CAMPFIRE_UPDATES: 'off',
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=0',
  WEBVIEW2_USER_DATA_FOLDER: path.join(dir, 'web'),
}
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const cli = (arg = '--status') =>
  spawnSync(path.join(exe, 'campfire-core.exe'), [arg], {
    encoding: 'utf8',
    windowsHide: true,
    env,
    timeout: 4000,
  })
let app,
  browser,
  errors = qa?.errors ?? []
const snapshot = () => (qa ? qa.status() : JSON.parse(cli().stdout))
async function start() {
  browser = null
  if (qa) {
    browser = await qa.open()
    await browser.locator('.brand').waitFor()
    return browser
  }
  env.WEBVIEW2_USER_DATA_FOLDER = fs.mkdtempSync(path.join(dir, 'view-'))
  app = spawn(path.join(exe, 'campfire.exe'), [], { env, windowsHide: true, stdio: 'ignore' })
  const active = path.join(env.WEBVIEW2_USER_DATA_FOLDER, 'EBWebView', 'DevToolsActivePort')
  for (let i = 0; i < 70 && !fs.existsSync(active); i++) await wait(200)
  if (!fs.existsSync(active))
    throw Error('No devtools port in ' + dir + ' exit ' + app.exitCode + ' files ' + fs.readdirSync(dir))
  const port = Number(fs.readFileSync(active, 'utf8').split('\n')[0])
  const url = 'http://127.0.0.1:' + port
  for (let i = 0; i < 50; i++) {
    try {
      browser = await chromium.connectOverCDP(url, { timeout: 2500 })
      break
    } catch {
      await wait(200)
    }
  }
  const ctx = browser.contexts()[0]
  for (let i = 0; i < 30 && !ctx.pages().length; i++) await wait(250)
  const pg = ctx.pages()[0]
  pg.on('pageerror', (e) => errors.push(e.message))
  pg.on('console', (m) => {
    if (['warning', 'error'].includes(m.type())) errors.push(m.text())
  })
  pg.setDefaultTimeout(5000)
  await pg.locator('.brand').waitFor()
  console.log(await pg.title(), await pg.evaluate(() => [innerWidth, innerHeight]))
  return pg
}
async function closeApp() {
  if (browser) await browser.close().catch(() => {})
  if (app && app.exitCode == null) app.kill()
  await wait(700)
}
async function run() {
  console.log('qa', dir)
  if (qa) {
    await qa.start()
    qa.dispatch({ type: 'watch', value: false })
  }
  const pg = await start()
  const click = (name) => pg.getByRole('button', { name, exact: true }).click()
  await pg.screenshot({ path: '.tools/normal.png' })
  await click('冒险与地图')
  await reveal(pg, 'fallback')
  await click('还没领')
  await reveal(pg, 'reports')
  await click('我回城了')
  await pg.keyboard.press('Escape')
  await pg.locator('header').getByText(/等待停稳/).waitFor()
  await pg.screenshot({ path: '.tools/wait.png' })
  await click('冒险与地图')
  await reveal(pg, 'fallback')
  await click('已领取')
  await pg.keyboard.press('Escape')
  await click('设置与工具')
  await click('提醒依据与记录')
  await pg.getByText('当前没有需要提醒的事项。').waitFor()
  await pg.keyboard.press('Escape')
  await click('冒险与地图')
  await reveal(pg, 'reports')
  await click('我进图了')
  await pg.keyboard.press('Escape')
  await click('设置与工具')
  await click('自己试试 · 15 分钟')
  await pg.keyboard.press('Escape')
  await pg.getByText(/专注中/).waitFor()
  await click('常用提问')
  await click('帮我看看')
  await click('再提示一点')
  await pg.waitForFunction(() => document.querySelectorAll('article.coach,article.evidence').length > 1)
  assert.equal(snapshot().level, 2)
  await click('设置与工具')
  await pg.getByRole('button', { name: /恢复提醒/ }).click()
  await pg.keyboard.press('Escape')
  await pg.getByRole('textbox', { name: '和篝火说话' }).fill('回城提醒我核对冰抗')
  await click('发送')
  await click('冒险与地图')
  await reveal(pg, 'promise')
  await pg.locator('.saved').waitFor()
  await reveal(pg, 'reports')
  await click('我回城了')
  await pg.keyboard.press('Escape')
  await pg.locator('header').getByText(/等待停稳/).waitFor()
  const state = snapshot()
  console.log('attached', state.elapsed, state.note)
  await closeApp()
  await wait(8800)
  const after = snapshot()
  assert.equal(after.note, '')
  assert.equal(after.history.filter((x) => x.kind === 'alert').length, 1)
  console.log('background', after.elapsed, after.history.at(-1))
  const pg2 = await start()
  await pg2.locator('.alert').waitFor()
  await pg2.setViewportSize({ width: 890, height: 630 })
  await pg2.screenshot({ path: '.tools/small.png' })
  const overflow = await pg2.evaluate(() =>
    Array.from(document.querySelectorAll('button,aside,main,header,.entry'))
      .filter((e) => e.scrollWidth > e.clientWidth + 1)
      .map((e) => e.innerText.slice(0, 18)),
  )
  assert.deepEqual(overflow, [])
  await pg2.getByRole('button', { name: '设置与工具' }).click()
  await pg2.getByRole('button', { name: '新一局' }).click()
  await pg2.getByRole('button', { name: '开始新一局', exact: true }).click()
  await pg2.getByRole('button', { name: '设置与工具' }).click()
  await pg2.getByRole('button', { name: '提醒依据与记录' }).click()
  await reveal(pg2, 'activity')
  await pg2.getByText('等待第一次报点').waitFor()
  await pg2.keyboard.press('Escape')
  await pg2.getByRole('button', { name: '设置与工具' }).click()
  await pg2.getByRole('button', { name: '退出工作台与后台' }).click()
  await pg2
    .getByRole('button', { name: '完全退出', exact: true })
    .click({ noWaitAfter: true })
    .catch(() => {})
  await wait(1200)
  assert(!fs.existsSync(path.join(dir, 'endpoint.json')))
  assert.deepEqual(errors, [])
  console.log('ok')
}
run()
  .catch((e) => {
    console.error(e)
    process.exitCode = 1
  })
  .finally(async () => {
    await closeApp()
    if (qa) await qa.close()
    else cli('--stop')
  })
