// node scripts/profiles-smoke.cjs <unpacked preview> [--ui [screenshot-directory]]
// Synthetic WeGame rows only. Only the isolated Rust daemon and headless Edge run.
const fs = require('node:fs')
const assert = require('node:assert/strict')
const path = require('node:path')
const os = require('node:os')
const { createSession, delay } = require('./headless-workbench.cjs')
const { maps } = require('../data/poe2-cn.json')
const bin = process.argv[2] || 'target/release'
const names = ['假想一号', '假想二号', '假想三号', '假想四号', '假想五号']
const [a, b, c, d] = names
const friend = '同行路人'
const secret = '保密测试字样'
const same = (a, b) => assert.deepEqual(a, b)
const rank = (name, lv = 17) => ': ' + name + '（游侠）目前等级： ' + lv
const first = (name) => ': ' + name + ' 被击败了。'
const detail = (name) => ': ' + name + ' 被 虚拟首领 击败了。'
const death = (name) => [first(name), detail(name)]
const session = '[STARTUP] Game Start'
const enter = (name) => ': ' + name + ' 进入了此区域。'
const leave = (name) => ': ' + name + ' 离开了此区域。'
const at = (body, delta, pid, level) => ({ body, delta, pid, level })
const current = (s) => s.profiles.find((p) => p.id === s.profile)

function fixture() {
  const qa = createSession(bin)
  const progress = (n) => path.join(qa.dir, 'poe2-progress-v' + n + '.json')
  function seed(n, state) {
    fs.writeFileSync(progress(n), typeof state === 'string' ? state : JSON.stringify(state))
    return fs.readFileSync(progress(n))
  }
  const log = path.join(qa.dir, 'preview.log')
  function append(...items) {
    const now = Math.floor(os.uptime() * 1000)
    const rows = items.flat().map((item) => {
      const { body, delta = 0, pid = 123, level = 'INFO' } = typeof item === 'string' ? { body: item } : item
      return '2026/12/19 10:00:00 ' + (now + delta) + ' c0de0000 [' + level + ' Client ' + pid + '] ' + body + '\r\n'
    })
    fs.appendFileSync(log, rows.join(''))
  }
  function verify(s) {
    const { profiles, candidates, ...campaign } = s.campaign
    const outside = JSON.stringify({ ...s, campaign })
    for (const word of [secret, ...names, friend]) {
      assert(!outside.includes(word), 'Identity or chat in a public snapshot field')
    }
    assert(!JSON.stringify(s).includes(secret), 'Private chat included in a snapshot')
    assert(Array.isArray(profiles) && Array.isArray(candidates))
    return s.campaign
  }
  const state = () => verify(qa.status())
  const send = (type, value) => verify(qa.dispatch({ type, value }))
  const bind = (name, rev = state().revision) => send('bind_profile', rev + ':' + name)
  const mark = (key, status, rev = state().revision) => send('mark', rev + ':' + key + ':' + status)
  async function poll(reason, predicate) {
    for (let i = 0; i < 40; i++) {
      const s = state()
      if (predicate(s)) return s
      await delay(100)
    }
    assert.fail('Timed out: ' + reason + ' ' + JSON.stringify(state()))
  }
  async function ingest(...items) {
    append(...items)
    await delay(640) // daemon polls every 300 ms
    return state()
  }
  async function follow(name) {
    append(session, death(name))
    return poll('fresh paired result', (s) => s.identity === 'matched' && current(s).name === name)
  }
  return { ...qa, log, progress, seed, state, append, ingest, poll, send, bind, mark, follow }
}

const old = { profile: 2, auto_check: false, slots: [{ crow: 'done' }, { well: 'pending' }, { vows: 'skipped' }] }

async function migration(q, version) {
  const source = q.seed(version, old)
  if (version === 2) q.seed(1, { ...old, profile: 1 })
  q.append(death(b), rank(b))
  await q.start()
  let s = q.state()
  same([s.profile, s.autoCheck, s.marks], [2, false, old.slots[1]])
  assert(!fs.existsSync(q.progress(3)), 'Read-only inspection rewrote progress')
  assert(s.profiles.every((x) => !x.name), 'Historical identity applied automatically')
  s = q.send('profile', '2')
  s = q.bind(a)
  same([current(s).name, s.profile, s.marks], [a, 2, old.slots[1]])
  const rev = s.revision
  for (const slot of [1, 3]) {
    s = q.send('profile', String(slot))
    same([s.profile, s.marks, s.autoSwitch], [slot, old.slots[slot - 1], false])
  }
  same(q.mark('queen', 'done', rev).marks, old.slots[2])
  same(current(q.bind(b, rev)).name, '')
  same(current(q.bind(a)).name, '') // no duplicate binding
  same(current(q.bind(b)).name, b)
  same(current(q.bind('')).name, '')
  same(current(q.bind(b)).name, b)
  same(q.mark('queen', 'done').marks, { ...old.slots[2], queen: 'done' })
  q.send('profile', '3')
  same((await q.ingest(session, death(a))).profile, 3) // user chose manual
  await q.close()
  await q.start()
  s = q.state()
  same([s.profile, s.autoSwitch, current(s).name, s.marks.queen], [3, false, b, 'done'])
  same(fs.readFileSync(q.progress(version)), source)
  s = q.send('auto_switch', true)
  assert(s.autoSwitch)
  s = await q.follow(a)
  same([s.profile, s.marks], [2, old.slots[1]])
  same(fs.readFileSync(q.progress(version)), source)
  console.log('PASS v' + version + ' migration, 3 slots, bind/unbind, stale action, manual pin, restart, restore auto')
}

async function corruption(q, version) {
  q.seed(1, old)
  const bytes = q.seed(version, version === 3 ? '{' : { ...old, slots: [{}, {}, { unknown: 'done' }] })
  await q.start()
  assert(q.state().saveError)
  q.send('profile', '2')
  q.bind(a)
  q.mark('queen', 'done')
  await q.ingest(session, death(b))
  same(fs.readFileSync(q.progress(version)), bytes)
  if (version === 2) assert(!fs.existsSync(q.progress(3)))
  console.log('PASS damaged v' + version + ' never replaced by a new file or older progress')
}

async function protect(q) {
  q.seed(2, old)
  await q.start()
  const s = await q.follow(a)
  same([s.profile, s.marks], [4, {}])
  const save = JSON.parse(fs.readFileSync(q.progress(3)))
  same(save.slots.slice(0, 3), old.slots)
  console.log('PASS first auto-detection never appropriates a populated legacy slot')
}

async function rejectWeakEvidence(q) {
  q.append(death(a), rank(a, 9), session, first(b))
  await q.start()
  // A fresh detail cannot complete a historical death, even if ticks are close.
  q.append(detail(b), session, rank(c), first(c), session, leave(friend), rank(friend), death(friend))
  const tests = [
    [first(a), detail(b)], [first(b), '@路人: ' + secret, detail(b)],
    [at(first(c), -110), detail(c)], [at(first(d), -15000), at(detail(d), -15000)],
    [at(first(a), 0, 123), at(detail(a), 0, 456)],
    [at(first(a), 0, 123, 'DEBUG'), detail(a)], ['#' + secret + ': ' + first(a), detail(a)],
    [enter(b), rank(b), death(b)], [leave(d), death(d)],
    [rank(a, 0), rank(b, 110)], [rank('@' + secret)], [rank('测试:' + secret)]
  ]
  for (const rows of tests) q.append(session, rows)
  const s = await q.ingest(session, rank(c), first(c), leave(friend), rank(friend), first(friend))
  assert(s.profiles.every((p) => !p.name))
  same([s.profile, s.identity, s.marks], [1, 'waiting', {}])
  assert(s.candidates.some((p) => p.name === c && p.class === '游侠' && p.level === 17))
  assert(!s.candidates.some((p) => p.name === friend))
  assert(!fs.existsSync(q.progress(3)))
  for (const name of ['@' + secret, 'x'.repeat(41), '<tag>', 'a:b']) {
    same(current(q.bind(name)).name, '')
  }
  console.log('PASS historical, stale, unmatched, foreign PID, delayed, chat, debug, invalid, peer and weak rows rejected')
}

async function switchAndPersist(q) {
  await q.start()
  const selected = []
  for (const [i, who] of names.entries()) {
    const s = await q.follow(who)
    selected.push(s.profile)
    same([current(s).name, s.marks], [who, {}])
    const key = ['queen', 'well', 'vows', 'crow', 'kabala'][i]
    same(q.mark(key, 'done').marks, { [key]: 'done' })
  }
  same(new Set(selected).size, 5)
  const initial = await q.follow(a)
  same(initial.marks, { queen: 'done' })
  const stale = initial.revision
  const p = await q.ingest(rank(b), enter(c), rank(c), death(c), leave(c))
  same(current(p).name, a)
  same(p.marks, { queen: 'done' })
  const connected = 'Connected to example.invalid'
  let s = await q.ingest(connected, enter(b), rank(b), first(b), detail(b), leave(b))
  same([s.profile, s.locked], [initial.profile, true])
  same(q.mark('kabala', 'done').marks, initial.marks)
  s = await q.ingest(connected, rank(b, 21))
  same([s.profile, s.identity, current(s).level, s.marks], [selected[1], 'matched', 21, { well: 'done' }])
  same(q.mark('kabala', 'done', stale).marks, s.marks)
  same(q.send('mark', 'kabala:done').marks, s.marks)
  same(q.bind('', stale).profile, s.profile)
  s = await q.follow(a)
  same(q.mark('kabala', 'done', stale).marks, initial.marks)
  same(s.profile, initial.profile)
  assert(s.revision !== stale, 'A to B to A should invalidate the original receipt')
  s = await q.ingest(connected, rank(b, 12))
  same([s.profile, s.locked], [initial.profile, true])
  q.area('G2_4_1', '克斯', 21)
  await q.poll('reconnected field awaiting identity', (s) => s.area === '克斯' && s.locked)
  assert.notEqual(q.status().overlay.reason, 'ready')
  s = await q.ingest(rank(b, 22))
  same([s.profile, s.locked, s.area, s.marks], [selected[1], false, '克斯', { well: 'done' }])
  same([q.status().overlay.reason, q.status().overlay.pending], ['ready', 2])
  s = await q.follow(a)
  same(q.mark('kabala', 'pending').marks.kabala, 'pending')
  s = await q.ingest('Abnormal disconnect: synthetic')
  assert(s.locked)
  same(q.mark('kabala', 'done').marks.kabala, 'pending')
  await q.close()
  q.append(session, rank(b), death(b)) // replayed only on startup
  await q.start()
  s = q.state()
  same([s.identity, s.profile, s.locked, s.marks.kabala], ['waiting', selected[0], true, 'pending'])
  same(s.profiles.map((p) => p.name), names)
  s = await q.follow(d)
  same(s.marks, { crow: 'done' })
  const saved = fs.readFileSync(q.progress(3), 'utf8')
  assert(!saved.includes(secret) && !saved.includes(friend))
  assert(!fs.existsSync(q.progress(3) + '.tmp'))
  console.log('PASS 5 roles, A-B-A, stale revision, bound teammate, lock, logout/replay, labels and per-role marks')
}

async function onboarding(q) {
  const source = q.seed(2, old)
  q.area('G2_4_1', '克斯', 21) // already playing, no name or level-up on record
  await q.start()
  const page = await q.open({ width: 890, height: 630 })
  const button = (name) => page.getByRole('button', { name, exact: true })
  await page.getByRole('heading', { name: '克斯', exact: true }).waitFor()
  await button('角色档案').click()
  const field = page.getByRole('textbox', { name: '角色名' })
  await field.waitFor()
  same(q.state().candidates, [])
  same(q.state().marks, old.slots[1])
  await field.fill(a)
  const bind = button('关联')
  const box = await bind.boundingBox()
  assert(box && box.x >= 0 && box.y >= 0 && box.x + box.width <= 890 && box.y + box.height <= 630)
  const destination = path.resolve(process.argv[4] || q.dir)
  fs.mkdirSync(destination, { recursive: true })
  await page.screenshot({ path: path.join(destination, 'profile-start.png'), animations: 'disabled' })
  await bind.click()
  const result = await q.poll('first manual association', (s) => s.identity === 'matched')
  same([result.profile, current(result).name, result.marks], [2, a, old.slots[1]])
  same(fs.readFileSync(q.progress(2)), source)
  same(q.errors, [])
  console.log('PASS already playing, old progress, no identity; manual association without new game events')
}

async function ui(q) {
  const destination = path.resolve(process.argv[4] || q.dir)
  fs.mkdirSync(destination, { recursive: true })
  q.seed(2, { ...old, profile: 1 })
  q.append(rank(a), rank(friend), enter(friend))
  await q.start()
  const page = await q.open({ width: 890, height: 630 })
  const role = (type, name) => page.getByRole(type, { name, exact: true })
  const button = (name) => role('button', name)
  const dialog = role('dialog', '角色档案')
  const explorer = role('dialog', '冒险与地图')
  const openExplorer = async () => {
    await button('冒险与地图').click()
    await explorer.waitFor()
  }
  const picker = role('combobox', '本机档案')
  const auto = role('switch', '自动切换档案')
  const input = role('textbox', '角色名')
  const open = async () => {
    if (!(await dialog.isVisible())) await button('角色档案').last().click()
    await picker.waitFor()
  }
  const close = async () => {
    if (await dialog.isVisible()) await button('关闭角色档案').click()
    await dialog.waitFor({ state: 'hidden' })
  }
  const shot = async (name) => {
    await page.mouse.move(0, 0)
    const issues = await page.evaluate(() => {
      const visible = [...document.querySelectorAll(
        'dialog[open], .profile-form, .dialog-content, .profile-entry, .profile-candidates, select, .atlas-tools',
      )].filter((el) => el.clientWidth)
      return visible.filter((el) => el.scrollWidth > el.clientWidth + 2)
        .map((el) => el.className || el.tagName)
    })
    assert.deepEqual(issues, [])
    await page.screenshot({ path: path.join(destination, name + '.png'), animations: 'disabled' })
  }
  const check = async (id, mode) => {
    const s = await q.poll('UI selection', (s) => s.profile === id && s.identity === mode)
    await delay(180)
    return s
  }
  const checkFullName = async (name, sample) => {
    for (const [width, height] of [[440, 460], [680, 620], [890, 630]]) {
      await page.setViewportSize({ width, height })
      const actor = dialog.locator('.profile-actor strong')
      await actor.waitFor()
      assert.equal(await actor.textContent(), name)
      assert(await actor.evaluate(n => n.parentElement.scrollWidth <= n.parentElement.clientWidth + 1))
      await shot('profile-' + sample + '-actor-' + width)
      await close()
      const entry = explorer.getByRole('button', { name: '角色档案', exact: true })
      await entry.focus()
      await page.keyboard.press('Tab')
      await page.keyboard.press('Shift+Tab')
      assert.equal(await entry.locator('span').textContent(), name)
      assert(await entry.evaluate(n => {
        const span = n.querySelector('span')
        const bounds = n.getBoundingClientRect()
        const panel = n.closest('dialog').getBoundingClientRect()
        return document.activeElement === n && n.matches(':focus-visible') &&
          getComputedStyle(n).outlineStyle !== 'none' && bounds.left >= panel.left &&
          bounds.right <= panel.right && bounds.top >= panel.top && bounds.bottom <= panel.bottom &&
          span.scrollWidth <= span.clientWidth + 1 && span.scrollHeight <= span.clientHeight + 1
      }), 'keyboard focus and full name at ' + width)
      await shot('profile-' + sample + '-map-' + width)
      await page.keyboard.press('Enter')
      await picker.waitFor()
    }
  }
  await open()
  assert(!((await dialog.innerText()).includes(friend)), 'Known teammate still offered')
  await shot('profile-candidate')
  await dialog.getByRole('button', { name: new RegExp(a) }).click()
  let s = await check(1, 'matched')
  same([current(s).name, s.marks], [a, old.slots[0]])
  await close()
  q.area('G2_4_1', '克斯', 21)
  await openExplorer()
  const firstTask = explorer.locator('.zone-task [role=checkbox]').first()
  await firstTask.waitFor()
  assert.match(await firstTask.innerText(), /狂蟒女王卡芭菈/)
  await firstTask.click()
  await q.poll('UI scoped mark', (s) => !!s.marks.queen)
  await shot('profile-bound')
  await open()
  await picker.selectOption('2')
  await check(2, 'manual')
  await open()
  assert(!await auto.isChecked())
  await input.fill(a)
  assert(await button('关联').isDisabled())
  await input.fill('角色:无效')
  assert(await button('关联').isDisabled())
  const long = '极长的虚构角色名'.repeat(4)
  await input.fill(long)
  await button('关联').click()
  s = await check(2, 'matched')
  same([current(s).name, s.marks], [long, old.slots[1]])
  await open()
  await shot('profile-long')
  await checkFullName(long, 'zh')
  await button('解除关联').click()
  await button('取消').click()
  same(current(q.state()).name, long)
  await button('解除关联').click()
  await button('确认解除').click()
  same((await check(2, 'manual')).marks, old.slots[1])
  await open()
  await picker.selectOption('new')
  same((await check(4, 'manual')).marks, {})
  await open()
  const latin = 'WideNameWW'.repeat(4)
  await input.fill(latin)
  await button('关联').click()
  assert.equal(current(await check(4, 'matched')).name, latin)
  await open()
  await checkFullName(latin, 'en')
  await button('解除关联').click()
  await button('确认解除').click()
  same((await check(4, 'manual')).marks, {})
  await open()
  await picker.selectOption('1')
  same((await check(1, 'manual')).marks.queen, 'done')
  await open()
  await button('我在玩这个角色').click()
  await check(1, 'matched')
  await close()
  q.append('Connected to example.invalid')
  await check(1, 'waiting')
  q.area('G2_4_1', '克斯', 21)
  await firstTask.waitFor()
  await page.waitForFunction(() => document.querySelector('.zone-task [role=checkbox]')?.disabled === true)
  await shot('profile-locked')
  await open()
  await button('我在玩这个角色').click()
  await check(1, 'matched')
  await close()
  same([q.status().overlay.reason, q.status().overlay.pending], ['ready', 1])
  q.append('Connected to example.invalid')
  await check(1, 'waiting')
  q.area('G2_4_1', '克斯', 21)
  await firstTask.waitFor()
  await page.setViewportSize({ width: 1200, height: 800 })
  await button('全部 ' + maps.length + ' 图').click()
  await button('关闭地图清单').waitFor()
  await open()
  await shot('profile-nested')
  await auto.click()
  await check(1, 'manual')
  await open()
  await auto.click()
  await check(1, 'waiting')
  await open()
  await button('我在玩这个角色').click()
  await check(1, 'matched')
  await close()
  await button('关闭地图清单').click()
  await q.follow(b)
  await openExplorer()
  await explorer.locator('.profile-entry').getByText(b, { exact: true }).waitFor()
  await shot('profile-switched')
  assert.deepEqual(q.errors, [])
  console.log('PASS candidate, manual bind/new, conflict, long label, modal, lock, restore, automatic switching; screenshots ' + destination)
}

async function runCase(test, ...args) {
  const qa = fixture()
  try {
    await test(qa, ...args)
  } finally {
    await qa.close()
  }
}

async function main() {
  if (process.argv[3] === '--ui') {
    await runCase(onboarding)
    return runCase(ui)
  }
  await runCase(rejectWeakEvidence)
  await runCase(protect)
  for (const v of [1, 2]) await runCase(migration, v)
  for (const v of [2, 3]) await runCase(corruption, v)
  await runCase(switchAndPersist)
}
main().catch((e) => { console.error(e); process.exitCode = 1 })
