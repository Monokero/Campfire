// node scripts/builds-engine.cjs target/debug <synthetic fixture dir> [evidence dir] [--online]
// Requires synthetic build.xml, build.code, resist.xml and, by default, the
// three pinned upstream files. Never use an account export or a live install.
const { harness, cnRing } = require('./builds-harness.cjs')
const { delay } = require('./headless-workbench.cjs')
const fs = require('node:fs')
const path = require('node:path')
const assert = require('node:assert/strict')
const { createHash } = require('node:crypto')

assert(process.argv[3] && !process.argv[3].startsWith('-'), 'supply the synthetic fixture folder')
const source = path.resolve(process.argv[3])
const evidence = path.resolve(process.argv[4] || '.tools/builds-evidence')
const offline = process.argv[5] !== '--online'
const version = '0.28.0'
const { qa, start, call, finish, current } = harness(process.argv[2] || 'target/debug')
const input = path.join(qa.dir, 'bd-offline')
const root = path.join(qa.dir, 'bd-pob2-' + version)
const stage = path.join(qa.dir, '.bd-pob2-preparing')
const files = [
  ['portable.zip', 'portable.zip'],
  ['wrapper.lua', 'HeadlessWrapper.lua'],
  ['runtime/_SimpleGraphic.def.lua', '_SimpleGraphic.def.lua'],
]
const result = { version, offline, progress: [], files: [], reports: {}, stopped: {}, checks: [] }
const imp = (text, source = 'current') => call({ type: 'import', source, text, remember: false })
const calc = (candidate = null, source = 'current') => ({ type: 'run', source, candidate })
const ring = item => ({ type: 'paste', slot: 'Ring 1', item })
const other = slot => ({ type: 'other', slot })
const read = file => fs.readFileSync(path.join(source, file), 'utf8')
const xml = read('build.xml')
const cnBoots = [
  '物品类别：鞋子', '稀有度：稀有', '岁月 疾行', '铁锻胫甲', '--------', '品质: +20%', '护甲: 68',
  '--------', '物品等级: 81', '等级: 11', '--------', '移动速度提高 25%', '火焰抗性 +41%', '+112 最大生命',
].join('\r\n')
const boots = item => ({ type: 'paste', slot: 'Boots', item })
function withBoots(text) {
  const item = [
    '    <Item id="4">', 'Rarity: RARE', 'Gold Steps', 'Iron Greaves', 'Armour: 57',
    'Quality: 0', 'Item Level: 82', 'LevelReq: 11', 'Implicits: 0', '+90 to maximum Life',
    '30% increased Movement Speed', '+37% to Fire Resistance', '    </Item>',
  ].join('\n')
  return text.replace('    <ItemSet', item + '\n    <ItemSet')
    .replace('      <Slot itemId="3"', '      <Slot itemId="4" name="Boots" />\n      <Slot itemId="3"')
}
function alterOneByte(file) {
  // Always mutate a dedicated QA copy, never a hardlink or the original file.
  assert([root, input].includes(path.dirname(file)))
  assert.equal(fs.lstatSync(file).nlink, 1)
  const fd = fs.openSync(file, 'r+')
  try {
    const value = Buffer.alloc(1)
    assert.equal(fs.readSync(fd, value, 0, 1, 22), 1)
    value[0] ^= 1
    assert.equal(fs.writeSync(fd, value, 0, 1, 22), 1)
  } finally { fs.closeSync(fd) }
}
async function install() {
  if (offline) {
    fs.mkdirSync(input)
    for (const [src, name] of files) fs.copyFileSync(path.join(source, src), path.join(input, name))
    // A mismatched helper must fail closed without network fallback.
    const second = path.join(input, files[1][1])
    alterOneByte(second)
    const bad = await finish({ type: 'install', version, offline }, 120000)
    assert.match(bad.problem, /SHA-256/)
    assert(!bad.installed && !fs.existsSync(root) && !fs.existsSync(stage))
    alterOneByte(second)
    result.checks.push('helper SHA-256 rejected; no staged files')
  }
  await assert.rejects(call({ type: 'install', version: 'bad', offline }), /版本/)
  await assert.rejects(call({ type: 'install', version, offline: !offline }), /来源/)
  const started = Date.now()
  let last
  const state = await finish({ type: 'install', version, offline }, 820000, job => {
    if (last !== job.phase || (result.progress.at(-1)?.percent ?? 0) + 5 <= job.percent) {
      last = job.phase
      result.progress.push({ phase: job.phase, percent: job.percent, ms: Date.now() - started })
    }
  })
  result.installMs = Date.now() - started
  assert(state.installed && !state.problem && !fs.existsSync(stage), state.problem)
  const names = fs.readdirSync(root).sort()
  assert.deepEqual(names, ['LICENSE.md', 'lua-utf8.dll', 'lua51.dll', 'scripts.dat', 'vcruntime140.dll'])
  result.files = names.map(name => {
    const body = fs.readFileSync(path.join(root, name))
    return { name, bytes: body.length, sha256: createHash('sha256').update(body).digest('hex') }
  })
  result.installedBytes = result.files.reduce((n, file) => n + file.bytes, 0)
  console.log('Installed', result.installedBytes, 'bytes in', result.installMs, 'ms')
}
async function report(name, op) {
  const response = await finish(op)
  const r = response.report
  assert(r && !response.job && !response.problem, response.problem || 'missing report')
  assert(r.peakBytes > 0 && r.peakBytes < 1280 * 1024 * 1024)
  assert(r.elapsedMs > 0 && r.elapsedMs < 35000)
  assert.equal(r.conditions.version, version)
  assert.equal(r.conditions.skill, 'Infernal Step')
  assert.equal(r.conditions.oroLimited, true)
  assert.equal(r.conditions.flames, 3)
  assert(r.warnings.some(w => w.includes('不计嵌珠和自动得球，不能代表实战续航')))
  result.reports[name] = r
  console.log('Calculated', name, r.elapsedMs, 'ms', (r.peakBytes / 1048576).toFixed(1), 'MiB')
  return r
}
async function denied(name, op, match) {
  const state = await finish(op)
  assert(!state.report && !state.job, name + ' must stop before reporting numbers')
  assert.match(state.problem, match)
  result.stopped[name] = state.problem
}
async function compare() {
  const first = await report('baseline', calc())
  const target = await report('code', calc(null, 'target'))
  assert.deepEqual(first.before, target.before)
  assert.deepEqual(first.conditions, target.conditions)
  assert.equal(first.before.life, 1216)
  assert.equal(first.before.fireResist, -37)
  assert.equal(first.before.selfHit, 1644)
  assert.equal(first.before.totalDps.toFixed(2), '761.06')
  assert.equal(first.before.effectiveLife.toFixed(2), '882.97')
  assert.equal(target.source, 'target')
  const cn = await report('ring', calc(ring(cnRing)))
  assert.deepEqual(cn.before, first.before)
  assert.deepEqual(cn.conditions, first.conditions)
  assert.equal(cn.after.life, 1197)
  assert.equal(cn.after.fireResist, -30)
  assert.equal(cn.after.selfHit - cn.after.availableLife, 363)
  assert.equal(cn.after.totalDps.toFixed(2), '818.87')
  assert.equal(cn.after.effectiveLife.toFixed(2), '879.49')
  // A real SaveDB("code") export includes ModRange even on fixed rolls.
  const ranges = [1, 2, 3].map(id => '<ModRange id="' + id + '" range="0.5"/>').join('')
  const fixed = xml.replace('+48 to maximum Life', '+93 to maximum Life')
    .replace('Adds 5 to 10 Fire Damage to Attacks', 'Adds 5 to 10 Fire Damage to Attacks\n' + ranges)
  await imp(fixed, 'target')
  const life = await report('singleAffix', calc(other('Ring 1')))
  assert.deepEqual(life.before, first.before)
  assert.equal(life.after.life - life.before.life, 45)
  assert.equal(life.after.totalDps, life.before.totalDps)
  assert.equal(life.after.fireResist, life.before.fireResist)
  assert.equal(life.after.effectiveLife.toFixed(2), '915.65')
  await imp(read('resist.xml'), 'target')
  const resist = await report('resist', calc(other('Ring 1')))
  assert.deepEqual(resist.before, first.before)
  assert.equal(resist.after.fireResist, 15)
  assert.equal(resist.after.availableLife - resist.after.selfHit, 177)
  assert.equal(resist.after.totalDps, resist.before.totalDps)
  const restored = await report('restored', calc())
  assert.deepEqual(first.before, restored.before)
  assert.deepEqual(first.conditions, restored.conditions)
  result.checks.push('XML == compressed code; every replacement reloaded and restored; unchanged final baseline')
  const swap = xml.replaceAll('weaponSet="1"', 'weaponSet="2"').replace('name="Weapon 1"', 'name="Weapon 1 Swap"')
  await imp(swap)
  const second = await report('secondWeaponSet', calc(ring(cnRing)))
  assert.equal(second.conditions.weaponSet, 2)
  assert.deepEqual(second.before, first.before)
  assert.deepEqual(second.after, cn.after)
  const base = withBoots(xml)
  const comparable = base.replace('30% increased Movement Speed', '25% increased Movement Speed')
    .replace('+90 to maximum Life', '+112 to maximum Life').replace('+37% to Fire Resistance', '+41% to Fire Resistance')
    .replace('Gold Steps', 'Frost Steps')
  await imp(base)
  await imp(comparable, 'target')
  const cnShoe = await report('boots', calc(boots(cnBoots)))
  assert.equal(cnShoe.before.armour, 57)
  assert.equal(cnShoe.after.armour, 68)
  assert.equal(cnShoe.before.movement, 30)
  assert.equal(cnShoe.after.movement, 25)
  assert.equal(cnShoe.before.life, 1306)
  assert.equal(cnShoe.after.life, 1328)
  const otherShoe = await report('otherBoots', calc(other('Boots')))
  assert.equal(otherShoe.after.armour, 57)
  assert.equal(otherShoe.after.movement, cnShoe.after.movement)
  assert.equal(otherShoe.after.life, cnShoe.after.life)
  await denied('defence mismatch', calc(boots(cnBoots.replace('护甲: 68', '护甲: 69'))), /防御值/)
  await denied('unknown CN affix', calc(ring(cnRing + '\n无法确认的附加属性')), /识别|支持|确认|核对/)
  await denied('weapon swap', calc(other('Weapon 1')), /部位|同槽|支持|位置|装备/)
  for (const [label, text] of [
    ['similar frenzy modifier', xml.replace('Gain 1 Frenzy Charge every', 'Gain 2 Frenzy Charges every')],
    ['only one unsupported line', xml.replace('Bejewelled', '')],
    ['different weapon', xml.replace("Oro's Sacrifice", 'Unverified Sword')],
  ]) {
    assert.notEqual(xml, text)
    await imp(text)
    await denied(label, calc(), /无法完整识别装备词缀/)
  }
  await imp(xml)
  const running = await call(calc(ring(cnRing)))
  assert(running.job)
  await delay(230)
  await call({ type: 'cancel', id: running.job.id })
  const cancelled = await finish({ type: 'status' })
  assert(!cancelled.problem && !cancelled.report && !cancelled.job)
  result.checks.push('cancelled job produced no report')
  alterOneByte(path.join(root, 'scripts.dat'))
  await denied('changed local scripts', calc(), /SHA-256/)
  await call({ type: 'uninstall' })
  assert(!fs.existsSync(root) && !fs.existsSync(stage))
  if (offline) for (const [, name] of files) assert(fs.existsSync(path.join(input, name)))
  result.checks.push('local file SHA-256 rejected; workers released all file locks; uninstall removed only owned files')
  const old = current()
  qa.dispatch({ type: 'reset' })
  assert.notEqual(current(), old)
  await assert.rejects(call({ type: 'status' }, old), /切换/)
  const fresh = await call({ type: 'status' }, current())
  assert(!fresh.current && !fresh.target && !fresh.report)
  result.checks.push('old scope rejected and temporary snapshots cleared after reset')
}
async function main() {
  await start()
  try {
    assert(xml.includes('999999') && xml.includes('Demo'), 'a dedicated synthetic fixture is required')
    await imp(xml)
    const state = await imp(read('build.code'), 'target')
    assert(!state.job && !state.installed && !fs.existsSync(root) && !fs.existsSync(stage))
    result.checks.push('no download on import')
    await assert.rejects(call(calc()), /安装/)
    await install()
    await compare()
    fs.mkdirSync(evidence, { recursive: true })
    const out = path.join(evidence, 'engine-' + (offline ? 'offline' : 'online') + '.json')
    fs.writeFileSync(out, JSON.stringify(result, null, 2))
    console.log('BD engine OK', result.checks)
  } finally {
    await qa.close()
    if (offline && fs.existsSync(input)) {
      for (const [, name] of files) {
        const copy = path.join(input, name)
        if (fs.existsSync(copy)) fs.unlinkSync(copy)
      }
      fs.rmdirSync(input)
    }
  }
}
main().catch(e => { console.error(e); process.exitCode = 1 })
