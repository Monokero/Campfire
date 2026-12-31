// node scripts/workbench-smoke.cjs target/release [screenshot directory]
// The workbench stays entirely in headless Edge. Only synthetic log rows are used.
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')
const { execFileSync } = require('node:child_process')
const { createSession, delay, reveal } = require('./headless-workbench.cjs')
const { maps } = require('../data/poe2-cn.json')

const qa = createSession(process.argv[2])
const output = path.resolve(process.argv[3] || '.tools/workbench')
fs.mkdirSync(output, { recursive: true })

async function fits(page) {
  const clipped = await page.evaluate(() => {
    const selectors = 'header,aside,main,button,summary,dialog,.entry,.banner,[role=tooltip],' +
      '.zone-task,.zone-card,.reward-progress,.zone-detail,.entry-detail,.overlay-choices,.atlas-shell'
    const list = Array.from(document.querySelectorAll(selectors))
    const issues = [document.documentElement, ...list]
      .filter((item) => item.clientWidth && item.scrollWidth > item.clientWidth + 1)
      .map((item) => item.getAttribute('aria-label') || item.className || item.tagName)
    for (const count of document.querySelectorAll('.reward-progress strong')) {
      const range = document.createRange()
      range.selectNodeContents(count)
      if (new Set(Array.from(range.getClientRects(), (r) => r.top)).size > 1)
        issues.push('wrapped reward count ' + count.innerText)
    }
    return issues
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
  const icons = await page.locator('header button.icon-button:visible:enabled, .shortcuts button.icon-button:visible:enabled, .entry button.icon-button:visible:enabled').all()
  assert(icons.length >= 9, 'Common actions including equipment and voice should expose accessible hints')
  for (const icon of icons) {
    const label = await icon.getAttribute('aria-label')
    assert.match(label, /\p{Script=Han}/u)
    await icon.hover()
    await visibleOnScreen(tooltip)
    assert.match(await tooltip.innerText(), /\p{Script=Han}/u)
    await page.mouse.move(0, 0)
    await tooltip.waitFor({ state: 'hidden' })
    if (label === '截图与装备' || label === '语音输入') {
      await icon.focus()
      await page.keyboard.press('Shift+Tab')
      await page.keyboard.press('Tab')
      assert(await icon.evaluate(el=>el.matches(':focus-visible') && parseFloat(getComputedStyle(el).outlineWidth)>=2))
      await visibleOnScreen(tooltip)
      await page.keyboard.press('Escape')
      await tooltip.waitFor({ state:'hidden' })
    }
  }
  // Return to the same button by keyboard, with the pointer elsewhere.
  await icons[0].focus()
  await page.keyboard.press('Tab')
  await page.keyboard.press('Shift+Tab')
  assert(await icons[0].evaluate((btn) => btn === document.activeElement))
  await visibleOnScreen(tooltip)
  await page.keyboard.press('Escape')
  await tooltip.waitFor({ state: 'hidden' })
  console.log('PASS: accessible hover hints for ' + icons.length + ' shell buttons and keyboard focus')
}

async function run() {
  // Same companion as the preview package. The isolated, hidden daemon passes
  // --start-hidden and gives the demo its own process-specific stop signal.
  const csc = path.join(process.env.SystemRoot, 'Microsoft.NET/Framework64/v4.0.30319/csc.exe')
  const launcher = path.join(qa.dir, '克斯清单演示.exe')
  const { version } = require('../package.json')
  assert.match(version, /^\d+\.\d+\.\d+(?:-preview\.\d+)?$/)
  const resource = path.join(qa.dir, 'Version.cs')
  fs.writeFileSync(resource, 'internal static class PreviewVersion { public const string Product = "' +
    version + '"; public const string FileVersion = "' + version.replace('-preview.', '.') + '"; }')
  execFileSync(csc, [
    '/nologo', '/target:winexe', '/platform:x64', '/codepage:65001',
    '/reference:System.Windows.Forms.dll', '/out:' + launcher, path.resolve('scripts/KethDemo.cs'), resource,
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
    if (name !== 'tooltip') await page.mouse.move(0, 0)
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
  await visibleOnScreen(button('地图清单'))
  await visibleOnScreen(page.getByRole('textbox', { name: '和篝火说话' }))
  await shot('home')
  await testTips(page)
  await page.locator('.brand').click()
  await button('快速查价').hover()
  await visibleOnScreen(page.getByRole('tooltip'))
  await shot('tooltip')
  await button('模型设置').click()
  await button('Ollama').click()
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
  await page.getByRole('dialog', { name: '剧情地图清单' }).waitFor()
  await page.keyboard.press('Escape')
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  console.log('PASS: visible checklist at camp, automatic switch, demo actions, atlas access')

  const showMap = () => button('冒险与地图').click()
  const closeMap = async () => {
    await page.keyboard.press('Escape')
    await page.getByRole('dialog').waitFor({ state: 'hidden' })
  }
  await showMap()
  await visibleOnScreen(button('全部 ' + maps.length + ' 图'))
  await closeMap()
  await button('设置与工具').click()
  await button('提醒依据与记录').click()
  await page.locator('details.activity summary').waitFor()
  await closeMap()
  await page.mouse.move(0, 0)
  await visibleOnScreen(entry)
  await resize(440, 460)
  await testTips(page)
  await shot('home-compact')
  await entry.click()
  await visibleOnScreen(button('试用浮窗'))
  await shot('small-checklist')
  await closeMap()
  await button('地图清单').click()
  await button('选择地图').click()
  await page.getByRole('textbox', { name: '搜索地图与奖励' }).fill('驱灵祭坛')
  await page.locator('.zone-list button').filter({ hasText: '猎场' }).click()
  await page.locator('.entry-detail').first().getByRole('heading', { name: '驱灵祭坛' }).waitFor()
  await shot('compact-atlas')
  await closeMap()
  for (const [w, h] of [[680, 620], [890, 630], [1540, 900], [1200, 800]]) {
    await resize(w, h)
    await visibleOnScreen(entry)
    await visibleOnScreen(page.getByRole('textbox', { name: '和篝火说话' }))
    await shot('home-' + w)
  }
  qa.area('G1_11', '猎场')
  await page.getByRole('heading', { name: '猎场', exact: true }).waitFor()
  await showMap()
  const tasks = page.locator('.zone-task [role=checkbox]')
  const task = (title) => tasks.filter({ hasText: title })
  const progress = async (permanent, recommended) => {
    const bars = page.locator('.atlas-summary .reward-progress')
    const count = (tier) => bars.locator('[data-priority="' + tier + '"] strong').innerText()
    const required = maps.flatMap((m) => m.rewards).filter((r) => r.priority === '必拿').length
    assert.equal(await count('必拿'), permanent + ' / ' + required)
    const total = maps.flatMap((m) => m.rewards).filter((r) => r.priority === '推荐').length
    assert.equal(await count('推荐'), recommended + ' / ' + total)
  }
  const check = async (title, checked) => {
    await task(title).click()
    await task(title).and(page.locator('[aria-checked="' + checked + '"]')).waitFor()
  }
  assert.equal(await tasks.count(), 3)
  assert.match(await task('驱灵祭坛').innerText(), /4级未切割的技能宝石/)
  assert.match(await task('树精法阵').innerText(), /1级未切割的辅助宝石/)
  await progress(0, 0)
  await shot('hunting-workbench')
  await closeMap()
  await entry.click()
  await dialog.getByText(/本图有 3 项待办/).waitFor()
  await shot('hunting-priorities')
  const toggle = async (name, on) => {
    await dialog.getByRole('button', { name, pressed: !on }).click()
    await dialog.getByRole('button', { name, pressed: on }).waitFor()
  }
  await toggle('推荐', false)
  await dialog.getByText(/本图有 1 项待办，另有 2 项已筛除/).waitFor()
  await toggle('可选', true)
  await toggle('探索', true)
  assert.deepEqual(qa.status().overlay.priorities,
    { recommended: false, optional: true, exploration: true })
  await toggle('可选', false)
  await toggle('探索', false)
  await button('查看全部地图').click()
  const atlas = page.getByRole('dialog', { name: '剧情地图清单' })
  const search = atlas.getByRole('textbox', { name: '搜索地图与奖励' })
  await atlas.getByRole('button', { name: '第三章' }).click()
  await atlas.getByRole('heading', { name: '飞沙沼泽', exact: true }).waitFor()
  await shot('act-three')
  for (const [query, area, wanted] of [
    ['技能加孔', '飞沙沼泽', '低等工匠石'],
    ['打孔', '飞沙沼泽', '低等工匠石'],
    ['装备打孔', '熔火宝库', '巧匠石'],
    ['9级宝石', '飞沙沼泽', '9级未切割的技能宝石'],
    ['宝石匠的棱镜', '神主庄园', '宝石匠的棱镜'],
    ['费欧普罗斯贫民窟', '费欧普洛斯贫民窟', '货箱'],
  ]) {
    await search.fill(query)
    await atlas.locator('.zone-list button').filter({ hasText: area }).click()
    assert((await atlas.locator('.entry-detail').first().innerText()).includes(wanted))
  }
  await search.fill('奉献之核')
  await atlas.locator('.zone-list button').filter({ hasText: '乌扎尔' }).click()
  await atlas.getByRole('button', { name: '查看阿戈拉特的最终奖励' }).click()
  await atlas.getByRole('heading', { name: '阿戈拉特', exact: true }).waitFor()
  await atlas.getByRole('button', { name: '奉献之核', exact: true }).click()
  await atlas.getByRole('heading', { name: '乌扎尔', exact: true }).waitFor()
  for (const [chapter, area, count] of [['第四章', '掠夺点', 4], ['第六章', '奥莉安娜之梦', 3]]) {
    await atlas.getByRole('button', { name: chapter }).click()
    await atlas.locator('.zone-list button').filter({ hasText: area }).click()
    assert.equal(await atlas.locator('.prereq button').count(), count)
    await fits(page)
  }
  for (const query of ['驱灵祭坛', '4级宝石']) {
    await search.fill(query)
    await atlas.locator('.zone-list button').filter({ hasText: '猎场' }).click()
    await atlas.locator('.entry-detail').first().getByRole('heading', { name: '驱灵祭坛' }).waitFor()
    assert.equal(await atlas.locator('.entry-detail').count(), 3)
  }
  await atlas.locator('.entry-detail').first().locator('summary').click()
  await atlas.getByText(/在驱灵祭坛圈内击杀足够的怪物/).waitFor()
  await shot('hunting-atlas')
  await resize(890, 630)
  await shot('hunting-atlas-small')
  await button('关闭地图清单').click()
  await showMap()
  for (const item of await tasks.all()) await visibleOnScreen(item)
  await shot('hunting-small')
  await check('驱灵祭坛', true)
  assert.deepEqual(qa.status().campaign.marks, { 'hunting-ritual': 'done' })
  await progress(0, 1)
  await check('悬铃巨鸦', true)
  assert.equal(qa.status().campaign.next, '')
  await progress(1, 1)
  await closeMap()
  await entry.click()
  await dialog.getByText(/还有 1 项待办未选入浮窗/).waitFor()
  await toggle('推荐', true)
  await dialog.getByText(/本图有 1 项待办/).waitFor()
  await button('关闭置顶清单').click()
  await showMap()
  await check('树精法阵', true)
  await progress(1, 2)
  assert.equal(qa.status().overlay.reason, 'empty')
  await check('驱灵祭坛', false)
  await progress(1, 1)
  assert.deepEqual(qa.status().campaign.marks, { crow: 'done', 'hunting-dryad': 'done' })
  await closeMap()
  qa.area('G1_7', '永恒园林')
  await page.getByRole('heading', { name: '永恒园林', exact: true }).waitFor()
  await showMap()
  assert.equal(await tasks.count(), 4)
  for (const item of await tasks.all()) await visibleOnScreen(item)
  await shot('cemetery-small')
  await reveal(page, 'reports')
  await button('我回城了').click()
  await page.getByRole('button', { name: '我回城了', pressed: true }).waitFor()
  assert.equal(qa.status().sensing.manual, true)
  assert.equal(qa.status().overlay.reason, 'waiting')
  await page.locator('details.reports summary').click()
  await closeMap()
  await resize(1200, 800)
  console.log('PASS: Hunting Grounds, progress, category switches, gem search, four rows, manual report')
  qa.area('G2_4_1', '克斯', 21)
  await page.getByRole('heading', { name: '克斯', exact: true }).waitFor()
  await shot('keth')
  await entry.click()
  await dialog.getByText(/本图有 2 项待办/).waitFor()
  await shot('keth-checklist')
  qa.dispatch({ type: 'mark', value: 'queen:done' })
  await dialog.getByText(/本图有 1 项待办/).waitFor()
  qa.area('G5_9', '塞西莉亚花园')
  await dialog.getByText(/还有 1 项待办未选入浮窗/).waitFor()
  await toggle('可选', true)
  await dialog.getByText(/本图有 1 项待办/).waitFor()
  await toggle('可选', false)
  qa.area('G1_10', '盘根幽穴')
  await dialog.getByText(/本图暂无单列待办/).waitFor()
  qa.area('G3_17', '暗胧殿堂')
  await dialog.getByText(/这张图暂无特别需要留意的内容/).waitFor()
  qa.area('G3_1', '飞沙沼泽')
  await dialog.getByText(/本图有 2 项待办/).waitFor()
  await dialog.locator('strong').filter({ hasText: '飞沙沼泽' }).waitFor()
  await dialog.getByRole('button', { name: '关闭置顶清单' }).click()
  await dialog.waitFor({ state: 'hidden' })
  await page.close()
  const small = await qa.open({ width: 890, height: 630 })
  assert.equal(await small.getByRole('dialog').count(), 0)
  await visibleOnScreen(small.getByRole('button', { name: '地图清单', exact: true }))
  await visibleOnScreen(small.getByRole('button', { name: '置顶清单' }))
  await fits(small)
  assert.deepEqual(qa.errors, [])
  console.log('PASS: on-demand tools, viewport 440/680/890/1200/1540, Keth progress updates, zero-task zone')
}

run().catch((error) => {
  console.error(error)
  process.exitCode = 1
}).finally(qa.close)
