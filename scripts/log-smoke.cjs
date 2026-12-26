// node scripts/log-smoke.cjs target/release
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const { createSession, delay, reveal } = require('./headless-workbench.cjs')
const { maps, chapters } = require('../data/poe2-cn.json')
const qa = createSession(process.argv[2])
const { area, write, errors, status } = qa

async function testLegacySlots() {
  const test = createSession(process.argv[2])
  const v1 = path.join(test.dir, 'poe2-progress-v1.json')
  const v3 = path.join(test.dir, 'poe2-progress-v3.json')
  const legacy = {
    profile: 2, auto_check: false,
    slots: [{ wolf: 'done' }, { crow: 'done', queen: 'skipped' }, { sun: 'pending' }],
  }
  const original = JSON.stringify(legacy)
  fs.writeFileSync(v1, original)
  const modified = fs.statSync(v1).mtimeMs
  const select = (profile) => test.dispatch({ type: 'profile', value: String(profile) }).campaign
  try {
    await test.start()
    const initial = test.status().campaign
    assert.equal(initial.profile, 2)
    assert.equal(initial.autoCheck, false)
    assert.equal(initial.explicitCreation, false, 'Legacy slots allow new characters until a named profile is deleted')
    assert.deepEqual(initial.marks, legacy.slots[1])
    assert(!fs.existsSync(v3), 'Reading an old profile should not write a save')
    test.area('G1_11', '猎场')
    for (let i = 0; i < 50 && test.status().overlay.reason !== 'ready'; i++) await delay(100)
    assert.equal(test.status().overlay.pending, 2, 'The previously checked crow stays checked')
    test.dispatch({ type: 'mark', value: 'hunting-ritual:done' })
    legacy.slots[1]['hunting-ritual'] = 'done'
    assert.deepEqual(JSON.parse(fs.readFileSync(v3, 'utf8')), {
      ...legacy, auto_switch: true, people: {}, explicit_creation: false,
    })
    assert.deepEqual(select(3).marks, legacy.slots[2])
    assert.deepEqual(select(1).marks, legacy.slots[0])
    assert.deepEqual(select(2).marks, legacy.slots[1])
    await test.close()
    await test.start()
    assert.deepEqual(test.status().campaign.marks, legacy.slots[1])
    assert.equal(test.status().campaign.autoCheck, false)
    assert.equal(test.status().campaign.explicitCreation, false, 'Migration alone must not disable automatic creation')
    assert.equal(fs.readFileSync(v1, 'utf8'), original)
    assert.equal(fs.statSync(v1).mtimeMs, modified)
    console.log('PASS: read-only legacy migration, all three slots preserved, v3 preferred after restart')
  } finally {
    await test.close()
  }
}

async function run() {
  await testLegacySlots()
  area('G1_town', '克里费尔营地', 15)
  await qa.start()
  const page = await qa.open()
  const click = (name) => page.getByRole('button', { name, exact: true }).click()
  const title = (name) => page.getByRole('heading', { name, exact: true }).waitFor()
  await title('克里费尔营地')
  await page.locator('.past summary').filter({ hasText: '监听前的记录' }).waitFor()
  await reveal(page, 'past')
  await page.locator('.past li').first().waitFor()
  assert.equal(status().location, 'unknown')
  await reveal(page, 'fallback')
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
  assert.equal(live.campaign.profiles[0].name, '虚构角色')
  assert(!JSON.stringify({ ...live, campaign: undefined }).includes('虚构'))
  await click('常用提问')
  await click('我现在在哪？')
  await page.getByText(/最近一次记录是/).waitFor()
  await delay(350)
  await page.screenshot({ path: '.tools/log-workbench.png' })
  area('G1_town', '克里费尔营地', 15)
  await page.locator('footer').getByText(/等待停稳/).waitFor()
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
  await reveal(page, 'activity')
  await page.getByText('等待新事件', { exact: true }).waitFor()
  write(': 虚构角色（决斗者）目前等级： 14')
  area('G2_4_1', '克斯', 21)
  await title('克斯')
  await click('全部 ' + maps.length + ' 图')
  const dlg = page.getByRole('dialog')
  await dlg.getByRole('heading', { name: '克斯', exact: true }).waitFor()
  assert.equal(await dlg.locator('.zone-list button').count(), maps.filter((a) => a.act === 2).length)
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
  for (const { act, label } of chapters) {
    await click(label)
    const list = dlg.locator('.zone-list button')
    assert.equal(await list.count(), maps.filter((a) => a.act === act).length)
    await dlg.getByRole('button', { name: label, pressed: true }).waitFor()
    await click('永久')
    assert.equal(await list.count(), maps.filter((a) => a.act === act && a.rewards.some((r) => r.type === '永久')).length)
  }
  await click('第一章')
  await dlg.getByRole('textbox').fill('格鲁坎')
  await dlg.getByRole('heading', { name: '德莎尔的高塔' }).waitFor()
  await card('格鲁坎的姐妹').getByRole('button', { name: '让篝火引导我' }).click()
  await page.getByText(/高塔里的姐妹神龛点过了吗/).waitFor()
  await click('再提示一点')
  await page.getByText(/找神龛的互动提示/).waitFor()
  await click('直接说')
  await page.getByText(/核对闪电抗性奖励/).waitFor()
  area('G2_8', '德莎尔', 28)
  await title('德莎尔')
  area('G2_town', '阿杜拉的商队', 32)
  await title('阿杜拉的商队')
  await page.locator('footer').getByText(/等待停稳/).waitFor()
  await page.setViewportSize({ width: 1200, height: 800 })
  await page.screenshot({ path: '.tools/atlas-camp.png' })
  await page.locator('article.alert').waitFor({ timeout: 10500 })
  assert.match(status().history.at(-1).text, /最后的书信/)
  console.log('OK: all chapters, independent progress, linked relics, search, hints, caravan prompt')
  assert.deepEqual(errors, [])
  console.log('OK: historical, pause/resume, field, death, grants, chat, cancellation, reminder')
}
run()
  .catch((e) => {
    console.error(e)
    process.exitCode = 1
  })
  .finally(qa.close)
