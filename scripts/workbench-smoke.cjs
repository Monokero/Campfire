// node scripts/workbench-smoke.cjs target/release [screenshot directory]
// The workbench stays entirely in headless Edge. Only synthetic log rows are used.
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')
const { execFileSync } = require('node:child_process')
const { createSession, delay } = require('./headless-workbench.cjs')

const qa = createSession(process.argv[2])
const output = path.resolve(process.argv[3] || '.tools/workbench')
fs.mkdirSync(output, { recursive: true })

async function fits(page) {
  const clipped = await page.evaluate(() => {
    const selectors = 'header,aside,main,button,summary,dialog,.entry,.banner,[role=tooltip]'
    const list = Array.from(document.querySelectorAll(selectors))
    return [document.documentElement, ...list]
      .filter((item) => item.clientWidth && item.scrollWidth > item.clientWidth + 1)
      .map((item) => item.getAttribute('aria-label') || item.className || item.tagName)
  })
  assert.deepEqual(clipped, [])
}

async function visibleOnScreen(el) {
  await el.waitFor()
  const offscreen = await el.evaluate(async (node) => {
    if (node.getAttribute('role') === 'tooltip') {
      await Promise.all(node.getAnimations().map((animation) => animation.finished))
      if (getComputedStyle(node).opacity === '0') return true
    }
    const box = node.getBoundingClientRect()
    return box.x < 0 || box.y < 0 || box.right > innerWidth || box.bottom > innerHeight
  })
  assert(!offscreen, await el.innerText())
}

async function testTips(page) {
  const tooltip = page.getByRole('tooltip')
  const icons = await page.locator('header button.icon-button:visible:enabled').all()
  assert(icons.length >= 7, 'Common actions should be discoverable via icon buttons')
  for (const icon of icons) {
    const label = await icon.getAttribute('aria-label')
    assert.match(label, /\p{Script=Han}/u)
    await icon.hover()
    await visibleOnScreen(tooltip)
    assert.match(await tooltip.innerText(), /\p{Script=Han}/u)
    await page.mouse.move(0, 0)
    await tooltip.waitFor({ state: 'hidden' })
  }
  // Return to the same button by keyboard, with the pointer elsewhere.
  await icons[0].focus()
  await page.keyboard.press('Tab')
  await page.keyboard.press('Shift+Tab')
  assert(await icons[0].evaluate((btn) => btn === document.activeElement))
  await visibleOnScreen(tooltip)
  await page.keyboard.press('Escape')
  await tooltip.waitFor({ state: 'hidden' })
  console.log('PASS: accessible hover hints for ' + icons.length + ' header buttons and keyboard focus')
}

async function run() {
  // Same companion as the preview package. The isolated, hidden daemon passes
  // --start-hidden and gives the demo its own process-specific stop signal.
  const csc = path.join(process.env.SystemRoot, 'Microsoft.NET/Framework64/v4.0.30319/csc.exe')
  const launcher = path.join(qa.dir, '克斯清单演示.exe')
  execFileSync(csc, [
    '/nologo', '/target:winexe', '/platform:x64', '/codepage:65001',
    '/reference:System.Windows.Forms.dll', '/out:' + launcher, path.resolve('scripts/KethDemo.cs'),
  ], { windowsHide: true })
  await qa.start()
  assert.equal(qa.status().overlay.demo, 'off')
  qa.area('G1_town', '克里费尔营地', 15)
  const page = await qa.open()
  const button = (name) => page.getByRole('button', { name, exact: true })
  const entry = button('置顶清单')
  const dialog = page.getByRole('dialog', { name: '置顶清单', exact: true })
  const panelSwitch = page.getByRole('switch', { name: '自动显示置顶清单' })
  const shot = async (name) => {
    await fits(page)
    await page.screenshot({ path: path.join(output, name + '.png'), animations: 'disabled' })
  }
  const resize = async (width, height) => {
    await page.setViewportSize({ width, height })
    await page.waitForFunction((width) => innerWidth === width, width)
  }
  await page.getByRole('heading', { name: '克里费尔营地', exact: true }).waitFor()
  assert.equal(qa.status().overlay.reason, 'town')
  assert.match(await entry.innerText(), /置顶清单/)
  await visibleOnScreen(entry)
  await visibleOnScreen(button('全部 50 图'))
  await visibleOnScreen(page.getByRole('textbox', { name: '和篝火说话' }))
  await shot('home')
  await testTips(page)
  await page.locator('.brand').click()
  await button('模型设置').hover()
  await visibleOnScreen(page.getByRole('tooltip'))
  await shot('tooltip')
  await button('模型设置').click()
  await page.getByRole('textbox', { name: '本地模型名' }).waitFor()
  await page.keyboard.press('Escape')
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  await entry.click()
  await dialog.getByText(/城镇里自动隐藏/).waitFor()
  assert(await panelSwitch.isChecked())
  await shot('checklist')
  await button('关闭置顶清单').hover()
  await visibleOnScreen(dialog.getByRole('tooltip'))
  await panelSwitch.click()
  await dialog.getByText(/已关闭自动显示/).waitFor()
  assert.equal(qa.status().overlay.enabled, false)
  await panelSwitch.click()
  await dialog.getByText(/城镇里自动隐藏/).waitFor()
  assert.equal(qa.status().overlay.enabled, true)
  try {
    await button('试用浮窗').click()
    await button('结束演示').waitFor({ timeout: 14000 })
    assert.equal(qa.status().overlay.demo, 'on')
    await button('结束演示').click()
    await button('试用浮窗').waitFor({ timeout: 12000 })
    assert.equal(qa.status().overlay.demo, 'off')
  } finally {
    for (let i = 0; i < 40; i++) {
      const state = qa.status().overlay.demo
      if (state === 'off' || state === 'failed' || state === 'missing') break
      if (state === 'on') qa.dispatch({ type: 'overlay_demo', value: false })
      await delay(200)
    }
  }
  assert.deepEqual(qa.status().campaign.marks, {})
  await button('查看全部地图').click()
  await page.getByRole('dialog', { name: '一、二章地图清单' }).waitFor()
  await page.keyboard.press('Escape')
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  console.log('PASS: visible checklist at camp, automatic switch, demo actions, atlas access')

  for (const name of ['冒险与地图', '提醒依据与记录']) {
    const side = button(name)
    assert.equal(await side.getAttribute('aria-expanded'), 'true')
    await side.click()
    assert.equal(await side.getAttribute('aria-expanded'), 'false')
  }
  await page.mouse.move(0, 0)
  await visibleOnScreen(entry)
  await shot('folded')
  await resize(890, 630)
  await testTips(page)
  await entry.click()
  await visibleOnScreen(button('试用浮窗'))
  await shot('small-checklist')
  await page.keyboard.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  await button('冒险与地图').click()
  await visibleOnScreen(button('全部 50 图'))
  await visibleOnScreen(entry)
  await visibleOnScreen(page.getByRole('textbox', { name: '和篝火说话' }))
  await page.mouse.move(0, 0)
  await shot('small')
  await button('提醒依据与记录').click()
  await visibleOnScreen(entry)
  await visibleOnScreen(page.getByRole('textbox', { name: '和篝火说话' }))
  await fits(page)
  await resize(1540, 900)
  await visibleOnScreen(entry)
  await shot('wide')
  await resize(1200, 800)
  if ((await button('提醒依据与记录').getAttribute('aria-expanded')) === 'false') {
    await button('提醒依据与记录').click()
  }
  qa.area('G2_4_1', '克斯', 21)
  await page.getByRole('heading', { name: '克斯', exact: true }).waitFor()
  await shot('keth')
  await entry.click()
  await dialog.getByText(/本图有 2 项待办/).waitFor()
  await shot('keth-checklist')
  qa.dispatch({ type: 'mark', value: 'queen:done' })
  await dialog.getByText(/本图有 1 项待办/).waitFor()
  qa.area('G1_1', '污流河畔')
  await dialog.getByText(/这张地图没有待办/).waitFor()
  await dialog.getByRole('button', { name: '关闭置顶清单' }).click()
  await dialog.waitFor({ state: 'hidden' })
  await page.close()
  const small = await qa.open({ width: 890, height: 630 })
  const right = small.getByRole('button', { name: '提醒依据与记录' })
  assert.equal(await right.getAttribute('aria-expanded'), 'false')
  await visibleOnScreen(small.getByRole('button', { name: '全部 50 图' }))
  await visibleOnScreen(small.getByRole('button', { name: '置顶清单' }))
  await fits(small)
  assert.deepEqual(qa.errors, [])
  console.log('PASS: collapse, viewport 890/1200/1540, Keth progress updates, zero-task zone')
}

run().catch((error) => {
  console.error(error)
  process.exitCode = 1
}).finally(qa.close)
