// Run the built React UI headlessly against the real daemon. Only Tauri's invoke bridge is replaced.
// No game file is opened. The mock writes synthetic rows to a private temporary directory.
const { chromium } = require('playwright-core')
const { spawn, execFileSync } = require('node:child_process')
const fs = require('node:fs')
const path = require('node:path')
const os = require('node:os')
const assert = require('node:assert/strict')

fs.mkdirSync('.tools', { recursive: true })
const dir = fs.mkdtempSync(path.resolve('.tools/log-qa-'))
const log = path.join(dir, 'Client.txt')
const env = { ...process.env, CAMPFIRE_DATA_DIR: dir, CAMPFIRE_POE2_LOG: log }
const core = path.resolve(process.argv[2] || 'portable', 'campfire-core.exe')
const options = { env, encoding: 'utf8', windowsHide: true }
const call = (...args) => JSON.parse(execFileSync(core, args, { ...options, timeout: 4000 }))
const status = () => call('--status')
const delay = (ms) => new Promise((r) => setTimeout(r, ms))
const write = (text) => {
  const kind = text.startsWith('Generating') ? 'DEBUG' : 'INFO'
  fs.appendFileSync(
    log,
    '2026/12/19 10:00:00 ' +
      Math.floor(os.uptime() * 1000) +
      ' c0de0000 [' +
      kind +
      ' Client 123] ' +
      text +
      '\r\n',
  )
}
function area(id, name, level = 10) {
  write('Generating level ' + level + ' area "' + id + '" with seed 0')
  write('[LOADING SCREEN] (' + name + ') Duration = 1.25 seconds')
}
let app, browser
async function run() {
  area('G1_town', '克里费尔营地', 15)
  app = spawn(core, [], { ...options, stdio: 'ignore' })
  const errors = []
  browser = await chromium.launch({ channel: 'msedge', headless: true })
  const page = await browser.newPage({ viewport: { width: 1200, height: 800 } })
  page.on('pageerror', (e) => errors.push(e.message))
  page.setDefaultTimeout(5500)
  await page.exposeFunction('bridge', (cmd, args) =>
    cmd === 'attach' ? status() : call('--send', JSON.stringify(args.action)),
  )
  await page.addInitScript(() => {
    window.__TAURI_INTERNALS__ = { invoke: (cmd, args) => window.bridge(cmd, args) }
  })
  await page.route('**/*', (route) => {
    const u = new URL(route.request().url())
    if (u.hostname !== 'campfire.invalid') return route.abort()
    let file = path.join(process.cwd(), 'dist', u.pathname === '/' ? 'index.html' : u.pathname)
    if (!file.startsWith(path.resolve('dist') + path.sep)) return route.abort()
    return route.fulfill({ path: file })
  })
  await page.goto('http://campfire.invalid/')
  const click = (name) => page.getByRole('button', { name, exact: true }).click()
  const title = (name) => page.getByRole('heading', { name, exact: true }).waitFor()
  await title('克里费尔营地')
  await title('监听前的记录')
  assert.equal(status().location, 'unknown')
  await page.locator('.fallback summary').click()
  await click('还没领')
  await click('暂停监听')
  await page.getByText('日志已暂停', { exact: true }).waitFor()
  area('G1_11', '猎场')
  await click('恢复监听')
  await title('猎场')
  assert.equal(status().sensing.events, 0)
  const start = Date.now()
  area('G1_13_1', '欧甘农地', 12)
  write(': 虚构角色（决斗者）目前等级： 13')
  write(': 虚构角色 被击败了。')
  write(': 虚构角色 被 虚构敌人 击败了。')
  write(': 你得到了 2 点天赋点数。')
  write(': 你得到了 2 点武器组天赋点。')
  await title('欧甘农地')
  console.log('append to heading, ms', Date.now() - start)
  const live = status()
  assert.equal(live.deaths, 1)
  assert.equal(live.sensing.events, 5)
  assert.equal(live.reward, 'pending')
  assert(!JSON.stringify(live).includes('虚构'))
  await click('我现在在哪？')
  await page.getByText(/最近一次记录是/).waitFor()
  await delay(350)
  await page.screenshot({ path: '.tools/log-workbench.png' })
  area('G1_town', '克里费尔营地', 15)
  await page.getByText(/等待停稳/).waitFor()
  write('Connecting to instance server at example.invalid')
  await title('切换区域中')
  assert.equal(status().waiting, null)
  area('HideoutSummit', '藏身处：众神高原', 65)
  await title('藏身处：众神高原')
  await page.setViewportSize({ width: 890, height: 630 })
  await page.screenshot({ path: '.tools/log-small.png' })
  assert.deepEqual(
    await page.evaluate(() =>
      Array.from(document.querySelectorAll('aside,main,header,.banner,button,.entry,.source'))
        .filter((el) => el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.className),
    ),
    [],
  )
  await page.locator('article.alert').waitFor({ timeout: 10500 })
  assert.equal(status().history.filter((h) => h.kind === 'alert').length, 1)
  await page.setViewportSize({ width: 1200, height: 800 })
  await click('新一局')
  await click('开始新一局')
  await page.getByText('等待新事件', { exact: true }).waitFor()
  area('G2_4_1', '克斯', 21)
  await title('克斯')
  await click('全部 50 图')
  const dlg = page.getByRole('dialog')
  await dlg.getByRole('heading', { name: '克斯', exact: true }).waitFor()
  assert.equal(await dlg.locator('.zone-list button').count(), 27)
  await page.screenshot({ path: '.tools/atlas-normal.png' })
  const card = (name) => dlg.locator('.entry-detail').filter({ hasText: name })
  await card('狂蟒女王卡芭菈').getByRole('button', { name: '已完成' }).click()
  await card('狂蟒女王卡芭菈').getByRole('button', { name: '已完成', pressed: true }).waitFor()
  assert.equal(status().campaign.next, '')
  assert.equal(status().campaign.marks.kabala, undefined)
  await click('查看巨人之谷的最终奖励')
  await dlg.getByRole('heading', { name: '远古誓言' }).waitFor()
  await page.setViewportSize({ width: 890, height: 630 })
  await page.screenshot({ path: '.tools/atlas-small.png' })
  assert.deepEqual(
    await dlg.evaluate((el) =>
      Array.from(el.querySelectorAll('nav,button,.zone-detail,.atlas-shell,.atlas-body'))
        .filter((n) => n.scrollWidth > n.clientWidth + 1)
        .map((n) => n.className),
    ),
    [],
  )
  await click('第一章')
  assert.equal(await dlg.locator('.zone-list button').count(), 23)
  await dlg.getByRole('textbox').fill('格鲁坎')
  await dlg.getByRole('heading', { name: '德莎尔的高塔' }).waitFor()
  await click('让篝火引导我')
  await page.getByText(/高塔里的姐妹神龛点过了吗/).waitFor()
  await click('再提示一点')
  await page.getByText(/找神龛的互动提示/).waitFor()
  await click('直接说')
  await page.getByText(/核对闪电抗性奖励/).waitFor()
  area('G2_8', '德莎尔', 28)
  await title('德莎尔')
  area('G2_town', '阿杜拉的商队', 32)
  await title('阿杜拉的商队')
  await page.getByText(/等待停稳/).waitFor()
  await page.setViewportSize({ width: 1200, height: 800 })
  await page.screenshot({ path: '.tools/atlas-camp.png' })
  await page.locator('article.alert').waitFor({ timeout: 10500 })
  assert.match(status().history.at(-1).text, /最后的书信/)
  console.log('OK: both chapters, independent progress, linked relics, search, hints, caravan prompt')
  assert.deepEqual(errors, [])
  console.log('OK: historical, pause/resume, field, death, grants, chat, cancellation, reminder')
}
run()
  .catch((e) => {
    console.error(e)
    process.exitCode = 1
  })
  .finally(async () => {
    if (browser) await browser.close()
    if (app && app.exitCode === null) {
      try {
        call('--stop')
      } catch {
        app.kill()
      }
      await delay(300)
    }
  })
