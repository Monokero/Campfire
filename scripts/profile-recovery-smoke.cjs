// node scripts/profile-recovery-smoke.cjs target/release [screenshot directory]
// No game or real profile access. Compile a console process that only waits
// for EOF so the OS supplies a live, disposable PID and real creation time.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { spawn, execFileSync } = require('node:child_process')
const { createSession, delay } = require('./headless-workbench.cjs')

const qa = createSession(process.argv[2], 9)
const output = process.argv[3] || qa.dir
const log = path.join(qa.dir, 'preview.log')
const save = path.join(qa.dir, 'poe2-progress-v3.json')
const source = path.join(qa.dir, 'wait.cs')
const binary = path.join(qa.dir, 'PathOfExile2_x64.exe')
const who = '虚构旅者'
const peer = '模拟队友'
const today = () => {
  const d = new Date()
  const two = n => String(n).padStart(2, '0')
  return [d.getFullYear(), two(d.getMonth() + 1), two(d.getDate())].join('/') + ' ' +
    [d.getHours(), d.getMinutes(), d.getSeconds()].map(two).join(':')
}
const login = 'Connected to example.invalid'
const rank = (name, level = 25) => ': ' + name + '（游侠）目前等级： ' + level
const pair = name => [': ' + name + ' 被击败了。', ': ' + name + ' 被 虚拟敌人 击败了。']
const field = ['Generating level 10 area "G1_11" with seed 42', '[LOADING SCREEN] (猎场) Duration = 1 seconds']
const alastara = ['Generating level 52 area "G4_8b" with seed 42', '[LOADING SCREEN] (阿拉斯塔) Duration = 9.12 seconds']
const get = () => qa.status().campaign
const send = (type, value) => qa.dispatch({ type, value }).campaign
const bind = () => send('bind_profile', get().revision + ':' + who)
const del = (id, rev = get().revision) => send('delete_profile', rev + ':' + id)
const until = async predicate => {
  for (let i = 0; i < 35; i++) {
    if (predicate()) return
    await delay(100)
  }
  assert.fail('isolated state timed out')
}
async function run() {
  fs.mkdirSync(output, { recursive: true })
  const demo = '克斯清单演示.exe'
  const packagedDemo = path.resolve(process.argv[2] || 'target/release', demo)
  if (fs.existsSync(packagedDemo)) fs.copyFileSync(packagedDemo, path.join(qa.dir, demo))
  fs.writeFileSync(source, 'class Wait { static void Main() { System.Console.ReadLine(); } }')
  execFileSync(path.join(process.env.SystemRoot, 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'),
    ['/nologo', '/out:' + binary, source], { windowsHide: true })
  const client = spawn(binary, { windowsHide: true, stdio: ['pipe', 'ignore', 'ignore'] })
  const append = (...items) => {
    const rows = items.flat().map(text => {
      const kind = text.startsWith('Generating') ? 'DEBUG' : 'INFO'
      return today() + ' ' + Math.floor(os.uptime() * 1000) + ' c0de0000 [' + kind + ' Client ' + client.pid + '] ' + text + '\r\n'
    })
    fs.appendFileSync(log, rows.join(''))
  }
  const seed = {
    slots: [{ crow: 'done' }, { queen: 'pending' }, { well: 'skipped' }],
    auto_switch: true, auto_check: true, profile: 2,
    people: { 1: { name: who, class: '游侠', level: 24 }, 2: { name: peer, class: '战士', level: 27 } },
  }
  fs.writeFileSync(save, JSON.stringify(seed))
  try {
    await delay(200)
    append(login, field, ': ' + peer + ' 进入了此区域。', rank(peer, 28), rank(who), '@模拟消息: 不应保留')
    await qa.start()
    assert.equal(get().identitySource, 'rank')
    assert.equal(get().profile, 1)
    const recovered = qa.status()
    assert(recovered.sensing.historical && recovered.sensing.restored)
    assert.equal(recovered.sensing.events, 0)
    assert.equal(recovered.overlay.pending, 2)
    assert.deepEqual(recovered.campaign.marks, seed.slots[0])
    assert.deepEqual(recovered.campaign.visited, [])
    assert.equal(recovered.campaign.next, '')
    assert.equal(recovered.location, 'unknown')
    assert(!fs.readFileSync(save, 'utf8').includes('不应保留'))
    await qa.close()
    // The latest complete pair may be entirely before a saved cursor.
    append(alastara)
    for (let i = 0; i < 2; i++) {
      await qa.start()
      const s = qa.status()
      assert.equal(s.campaign.identitySource, 'session')
      assert.equal(s.sensing.area, '阿拉斯塔')
      assert(s.sensing.historical && s.sensing.restored)
      assert.equal(s.sensing.events, 0)
      assert.equal(s.overlay.pending, 1)
      assert.equal(s.overlay.reason, 'ready')
      assert.deepEqual(s.campaign.visited, [])
      assert.equal(s.campaign.next, '')
      assert(!s.history.some(m => m.kind === 'alert'))
      assert.equal(qa.dispatch({ type: 'overlay', value: false }).overlay.reason, 'off')
      assert.equal(qa.dispatch({ type: 'overlay', value: true }).overlay.pending, 1)
      await qa.close()
    }
    for (const tail of [
      [field[0], alastara[1]], // known name, wrong ID
      [alastara[1]], // unmatched load after a valid pair
      ['Generating level 50 area "G4_town" with seed 1', '[LOADING SCREEN] (君锋镇) Duration = 1 seconds'],
    ]) {
      append(login, rank(who), alastara, tail)
      await qa.start()
      assert(!qa.status().sensing.restored)
      assert.equal(qa.status().overlay.pending, 0)
      await qa.close()
    }
    // Starting mid-load must suppress the previous map, without dropping the
    // generation needed by the live decoder for the incoming completion.
    append(login, rank(who), field, alastara[0])
    await qa.start()
    assert.equal(qa.status().overlay.pending, 0)
    append(alastara[1])
    await until(() => qa.status().overlay.reason === 'ready')
    assert.equal(qa.status().sensing.area, '阿拉斯塔')
    assert(!qa.status().sensing.historical && !qa.status().sensing.restored)
    await qa.close()
    console.log('PASS G4_8b before and after checkpoint, no replay, filters, mismatches, town, split loading')
    // New uncredentialed save, same client, login marker now beyond the cap.
    fs.writeFileSync(save, JSON.stringify(seed))
    const padding = today() + ' ' + Math.floor(os.uptime() * 1000) + ' c0de0000 [INFO Client ' + client.pid + '] ' + 'X'.repeat(590) + '\r\n'
    fs.appendFileSync(log, padding.repeat(7000))
    append(rank(who))
    await qa.start()
    assert(get().locked)
    send('profile', '1')
    assert.equal(bind().identitySource, 'confirmed')
    await qa.close()
    await qa.start()
    assert.equal(get().identitySource, 'session')
    assert(!qa.status().sensing.restored)
    append(field[0])
    await delay(450)
    await qa.close()
    append(': 当前聊天频道： 38', field[1])
    await qa.start()
    assert(get().locked)
    await qa.close()
    console.log('PASS login beyond 4 MiB stays pending, explicit checkpoint survives restart, split channel reset')
    append(login, field)
    await qa.start()
    assert(get().locked)
    assert.equal(qa.status().overlay.reason, 'identity')
    assert(!qa.status().sensing.restored)
    assert.equal(bind().identitySource, 'confirmed')
    assert.equal(qa.status().overlay.pending, 2)
    await qa.close()
    append(field)
    await qa.start()
    assert.equal(get().identitySource, 'session')
    assert(qa.status().sensing.historical && qa.status().sensing.restored)
    assert.equal(qa.status().overlay.pending, 2)
    append(field)
    await until(() => !qa.status().sensing.historical && qa.status().overlay.reason === 'ready')
    assert(!qa.status().sensing.restored)
    await qa.close()
    const original = fs.readFileSync(log)
    append(pair(who), pair(peer))
    await qa.start()
    assert(get().locked)
    await qa.close()
    fs.writeFileSync(log, original)
    append(rank(who, 3))
    await qa.start()
    assert(get().locked)
    await qa.close()
    fs.writeFileSync(log, original)
    append('Abnormal disconnect: synthetic')
    await qa.start()
    assert(get().locked)
    await qa.close()
    console.log('PASS live PID, bound rank, peer exclusion, manual continuation, no replay, conflict and disconnect')

    append(login, alastara, pair(who))
    await qa.start()
    assert.equal(get().identitySource, 'down')
    await qa.close()
    await qa.start()
    assert.equal(get().identitySource, 'session')
    const page = await qa.open({ width: 890, height: 630 })
    const button = name => page.getByRole('button', { name, exact: true })
    const screenshot = async name => {
      await page.mouse.move(1, 1)
      assert(await page.locator('dialog[open]').last().evaluate(el =>
        el.scrollHeight <= el.clientHeight + 1 && el.scrollWidth <= el.clientWidth + 1))
      await page.screenshot({ path: path.join(output, name + '.png') })
    }
    await button('置顶清单').click()
    await page.getByText('本次登录 · 清单已恢复 · 阿拉斯塔', { exact: true }).waitFor()
    await page.getByText(/本图有 1 项待办/).waitFor()
    await screenshot('restored-checklist')
    await page.keyboard.press('Escape')
    await button('角色档案').first().click()
    await page.getByText(/沿用本次游戏登录/).waitFor()
    await screenshot('profile-session')
    await button('删除档案').click()
    await page.keyboard.press('Escape')
    await button('删除档案').waitFor()
    assert.equal(get().profiles.length, 3)
    send('note', '提醒测试')
    await button('删除档案').click()
    await page.getByLabel('要删除的档案').selectOption('2')
    const revision = get().revision
    await button('确认删除').click()
    await until(() => get().profiles.length === 2)
    assert.equal(get().profile, 1)
    assert.equal(qa.status().note, '提醒测试')
    assert.equal(del(1, revision).profiles.length, 2)
    assert(!fs.readFileSync(save, 'utf8').includes(peer))
    await button('删除档案').click()
    await screenshot('profile-delete')
    await button('确认删除').click()
    await until(() => !qa.status().note)
    assert(!get().profiles.some(p => p.name))
    assert.equal(get().explicitCreation, true)
    assert.deepEqual(get().marks, {})
    assert.deepEqual(send('profile', '3').marks, { well: 'skipped' })
    assert.deepEqual(qa.errors, [])
    await qa.close()
    console.log('PASS dialog, Esc, target selection, stale delete, active context, unaffected other progress')

    await qa.start()
    assert(!get().profiles.some(p => p.name))
    assert(!get().candidates.some(p => p.name === who))
    del(3)
    assert.equal(get().profiles.length, 1)
    del(get().profile)
    assert.equal(get().profiles.length, 1)
    send('auto_switch', true)
    append(login, pair(who))
    await until(() => get().candidates.some(c => c.name === who))
    assert(!get().profiles.some(p => p.name))
    assert.deepEqual(get().marks, {})
    assert(!fs.readFileSync(save, 'utf8').includes(who))
    send('allow_profile_creation', String(get().revision))
    append(login, pair(who))
    await until(() => get().profiles.some(p => p.name === who))
    assert.deepEqual(get().marks, {})
    const bytes = fs.readFileSync(save)
    fs.mkdirSync(save + '.tmp')
    assert(del(get().profile).deleteError && get().profiles.some(p => p.name === who))
    assert(fs.readFileSync(save).equals(bytes))
    console.log('PASS restart, last profile, no automatic resurrection, deliberate re-enable and failed deletion rollback')
  } finally {
    client.stdin.end()
    await qa.close()
  }
}
run().catch(e => { console.error(e); process.exitCode = 1 })
