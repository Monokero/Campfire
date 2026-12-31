// node scripts/builds-workbench.cjs target/debug [evidence dir] [offline fixture dir]
// The real, isolated release daemon handles all profile, BD, advisor and pin data.
// All names, routes and mock model calls are synthetic, with an optional offline fixture.
const { harness, demo, cnRing } = require('./builds-harness.cjs')
const { createSession, delay } = require('./headless-workbench.cjs')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const http = require('node:http')
const net = require('node:net')
const { randomUUID } = require('node:crypto')
const path = require('node:path')
const zlib = require('node:zlib')
let qa, current, call
const evidence = path.resolve(process.argv[3] || '.tools/builds-evidence')
const fixture = process.argv[4] && path.resolve(process.argv[4])
fs.mkdirSync(evidence, { recursive: true })
const events = []
let page, turns = []
const local = http.createServer(async (req,res)=>{
  const chunks = []
  for await (const c of req) chunks.push(c)
  assert.equal(req.url,'/chat/completions')
  const body = JSON.parse(Buffer.concat(chunks).toString())
  turns.push(body)
  res.end(JSON.stringify({choices:[{message:{content:'合成的顾问答复'},finish_reason:'stop'}],
    usage:{prompt_tokens:11,completion_tokens:7,total_tokens:18}}))
})
const button = name => page.getByRole('button', { name, exact: true })
const click = async name => button(name).click()
const field = name => page.getByLabel(name, { exact: true })
const waitText = async t => page.getByText(t, { exact: false }).first().waitFor({ state: 'visible', timeout: 8000 })
const view = async () => page.locator('.builds').innerText()

async function shot(name) {
  await delay(200)
  const stats = await page.locator('.bd-body').evaluate(body => {
    const dialog = body.closest('dialog')
    const screen = dialog.getBoundingClientRect()
    const box = body.getBoundingClientRect()
    const outside = [...body.querySelectorAll('input, button, select, textarea, summary')].filter(el => {
      const r = el.getBoundingClientRect()
      return r.width && (r.left < box.left - 1 || r.right > box.right + 1)
    })
    return {
      width: innerWidth, height: innerHeight, fields: outside.map(el => el.getAttribute('aria-label') || el.tagName),
      overflow: body.scrollWidth - body.clientWidth, clipped: screen.left < 0 || screen.right > innerWidth || screen.top < 0 || screen.bottom > innerHeight,
      hidden: dialog.scrollHeight - dialog.clientHeight, scroll: body.scrollHeight - body.clientHeight,
    }
  })
  await page.screenshot({ path: path.join(evidence, name + '.png') })
  events.push({ name, ...stats })
  assert.equal(stats.clipped, false, name)
  assert(stats.overflow <= 1, name + ' overflow ' + stats.overflow)
  assert(stats.hidden <= 1, name + ' hidden ' + stats.hidden)
  assert.deepEqual(stats.fields, [], name)
}

async function select(slot) {
  const status = qa.status().campaign
  if (String(status.profile) !== slot) qa.dispatch({type:'profile',value:slot})
  const rev = qa.status().campaign.revision
  qa.dispatch({ type: 'bind_profile', value: rev + ':' + (slot==='1'?'合成旅者甲':'合成旅者乙') })
  assert.equal(qa.status().campaign.toolsReady,true)
  await delay(1450)
}

function advisor(op, scope) {
  const ep = JSON.parse(fs.readFileSync(path.join(qa.dir,'endpoint.json')))
  return new Promise((resolve,reject)=>{
    const socket=net.connect(ep.port,'127.0.0.1')
    socket.on('connect',()=>socket.write(JSON.stringify({token:ep.token,scope,advisor:op})+'\n'))
    socket.setTimeout(4000,()=>socket.destroy(new Error('timeout')))
    socket.on('error',reject)
    const parts=[]
    socket.on('data',chunk=>parts.push(chunk))
    socket.on('end',()=>{try{resolve(JSON.parse(Buffer.concat(parts).toString()))}catch(e){reject(e)}})
  })
}

async function ask(kind) {
  const count = turns.length
  await click('用于提问')
  const field = page.getByLabel('顾问问题',{exact:true})
  await field.waitFor()
  const question = await field.inputValue()
  assert(question.length<=300 && (kind==='route'?question.includes('火抗 75%'):
    /本人快照 85 级.*戒指 1.*1216→1197.*1644→1560.*不能代表实战续航/.test(question)),question)
  assert.doesNotMatch(question,/旅者甲|旅者乙|example|路线笔记|合成测试|刷图|快照原文|https?:|PathOfBuilding|BuildXML/)
  assert.equal(turns.length,count)
  await page.screenshot({path:path.join(evidence, kind+'-draft-440.png')})
  const removed = kind==='route'?'目标 85 级':'本人快照 85 级'
  assert(question.includes(removed))
  const edit = question.replace(removed, '等级已省略') + '请先按顺序说明。'
  await field.fill(edit)
  await click('预览发送内容')
  await button('确认发送一次').waitFor()
  assert.equal(turns.length,count)
  await click('确认发送一次')
  await waitText('合成的顾问答复')
  assert.equal(turns.length,count+1)
  const payload = JSON.stringify(turns[count])
  assert(payload.includes(edit))
  assert(!payload.includes(removed))
  assert.doesNotMatch(payload,/旅者甲|旅者乙|example|合成测试|镜像戒指|上一次答复|合成的顾问答复|image_url|PathOfBuilding/)
  if (kind==='report') assert(!payload.includes('手写路线'))
  await page.keyboard.press('Escape')
  await field.waitFor({state:'hidden'})
  await click('设置与工具')
  await click('图文顾问')
  await field.waitFor()
  assert.equal(await field.inputValue(),'')
  await page.keyboard.press('Escape')
}

async function bridge() {
  page = await qa.open({ width: 440, height: 460 })
  await page.exposeFunction('buildsQA', (cmd, args) => cmd === 'advisor_request' ?
    advisor(args.op,args.scope) : call(args.op, args.scope, cmd === 'pins_request'))
  await page.evaluate(() => {
    const old = window.__TAURI_INTERNALS__.invoke
    window.__TAURI_INTERNALS__.invoke = (cmd, args, opts) => {
      if (cmd === 'builds_request' || cmd === 'pins_request' || cmd === 'advisor_request') return window.buildsQA(cmd, args)
      return old(cmd, args, opts)
    }
  })
}
async function open() {
  await click('设置与工具')
  await click('BD 顾问')
  await page.locator('.builds .bd-card').first().waitFor({ state: 'visible' })
}
async function close() {
  await page.keyboard.press('Escape')
  await page.locator('.builds').waitFor({ state: 'hidden' })
}
async function anonymous() {
  await open()
  assert(!(await view()).includes('火闪打'))
  await shot('empty-unknown')
  await click('导入构筑')
  await field('PoB2 构筑码或 XML').fill('https://example.invalid/')
  await click('导入想抄的构筑')
  await waitText('不会自动访问')
  assert(!(await call({ type: 'status' })).target)
  await field('PoB2 构筑码或 XML').fill(zlib.deflateSync(Buffer.from(demo)).toString('base64url'))
  await click('导入想抄的构筑')
  await waitText('82 级快照')
  await shot('import-440')
  await click('正在用的')
  await field('PoB2 构筑码或 XML').fill(demo.replace('82', '71').replace('1_0', '8_0'))
  await click('导入正在用的构筑')
  await waitText('仅能预览')
  const checked = await call({ type: 'status' })
  assert.equal(checked.current.level, 71)
  assert.equal(checked.target.level, 82)
  assert(checked.current.restriction)
  await click('移除正在用的构筑')
  await click('确认')
  await field('PoB2 构筑码或 XML').waitFor()
  await click('返回 BD 顾问')
  await click('管理 BD')
  await shot('manage-440')
  await click('安装计算器')
  await waitText('473 MiB')
  await click('取消')
  assert.equal((await call({ type: 'status' })).job, null)
  assert(!fs.existsSync(path.join(qa.dir, '.bd-pob2-preparing')))
  await close()
}

async function routes() {
  await select('1')
  await open()
  await shot('empty-440')
  await click('新建路线')
  await field('路线名称').fill('火闪打 · 刷图')
  await field('阶段名称').fill('过渡')
  await field('目标等级').fill('85')
  await field('下一步大点').fill('补上火抗后再换戒指')
  await field('目标属性 1').fill('火抗 75%')
  await field('目标属性 2').fill('生命回复')
  await field('目标属性 3').fill('攻击速度')
  await shot('editor-440')
  await page.locator('summary', { hasText: '核心技能、预算与攻略' }).click()
  await field('核心技能').fill('火闪打')
  await field('预算').fill('2 神圣石')
  await page.getByPlaceholder('https://', { exact: true }).fill('https://example.org/plan')
  await field('路线笔记').fill('合成测试')
  await click('添加阶段')
  await field('阶段名称').fill('成型')
  await field('下一步大点').fill('核对属性需求')
  await field('目标属性 1').fill('力量')
  await click('保存并选用')
  await waitText('贴到右侧')
  await shot('route-440')
  await click('贴到右侧')
  await waitText('已贴到右侧')
  const pin = await call({ type: 'list' }, current(), true)
  assert.equal(pin.items.length, 1)
  assert.equal(pin.items[0].style.side, 'right')
  assert.match(pin.items[0].text, /火抗 75%.*生命回复.*攻击速度/)
  assert.match(pin.items[0].text, /目标 85 级/)
  await ask('route')
  await open()
  await page.setViewportSize({ width: 680, height: 620 })
  await delay(100)
  await shot('route-pin-680')
  await click('完成本阶段')
  await waitText('核对属性需求')
  await page.getByRole('button', { name: /我的路线/ }).click()
  await shot('routes-680')
  await page.locator('summary', { hasText: '复用路线模板' }).click()
  const template = await field('选中的路线模板').inputValue()
  assert(!/id|done|角色/.test(template))
  await close()
  await select('2')
  await open()
  assert(!(await view()).includes('火闪打'))
  await page.getByRole('button', { name: /我的路线/ }).click()
  await page.locator('summary', { hasText: '复用路线模板' }).click()
  await field('粘贴模板').fill(template)
  await click('新建独立副本')
  await field('路线名称').fill('另一角色副本')
  await click('保存并选用')
  await waitText('另一角色副本')
  assert((await view()).includes('补上火抗后再换戒指'))
  await close()
  await select('1')
  await open()
  assert((await view()).includes('核对属性需求'))
  await page.getByRole('button', { name: /我的路线/ }).click()
  await click('解绑')
  await click('选用')
  await click('删除 火闪打 · 刷图')
  await click('确认')
  await waitText('0 / 8')
  await close()
  await select('2')
  await open()
  assert((await view()).includes('另一角色副本'))
  await click('管理 BD')
  await click('清空本档')
  await click('确认')
  await waitText('新建路线')
  await close()

}

async function engine() {
  const dir = path.join(qa.dir, 'bd-offline')
  fs.mkdirSync(dir)
  // Test-only copies. User files are never renamed, modified or removed.
  for (const [src, name] of [['portable.zip','portable.zip'], ['wrapper.lua','HeadlessWrapper.lua'],
    ['runtime/_SimpleGraphic.def.lua','_SimpleGraphic.def.lua']]) {
    fs.copyFileSync(path.join(fixture,src), path.join(dir,name))
  }
  await open()
  await click('管理 BD')
  await click('离线安装')
  await waitText('不会联网')
  await click('确认')
  await page.getByText('移除计算器', { exact: true }).waitFor({ timeout: 100000 })
  await click('返回 BD 顾问')
  await click('导入构筑')
  await click('正在用的')
  await field('PoB2 构筑码或 XML').fill(fs.readFileSync(path.join(fixture,'build.xml'),'utf8'))
  await click('导入正在用的构筑')
  await click('试算')
  await click('粘贴换装')
  await field('替换部位').selectOption('Ring 1')
  await field('候选装备').fill(cnRing)
  await shot('compare-680')
  await click('同槽试算')
  await button('再算一次').waitFor({ timeout: 50000 })
  await shot('report-680')
  await page.setViewportSize({ width: 440, height: 460 })
  await shot('report-440')
  await click('贴到右侧')
  await waitText('已贴到右侧')
  const pins = await call({ type: 'list' }, current(), true)
  const result = pins.items.find(p => p.text.includes('不计嵌珠'))
  assert(result && result.text.includes('不能代表实战续航') && result.text.includes('363'))
  await ask('report')
  await open()
  await click('管理 BD')
  await click('移除计算器')
  await click('确认')
  await button('离线安装').waitFor()
  for (const name of ['portable.zip','HeadlessWrapper.lua','_SimpleGraphic.def.lua']) fs.unlinkSync(path.join(dir, name))
  fs.rmdirSync(dir)
  await close()
}

async function main() {
  await new Promise(resolve=>local.listen(0,'127.0.0.1',resolve))
  qa = createSession(process.argv[2] || 'target/debug',local.address().port)
  const helper = harness(undefined,qa)
  ;({current, call} = helper)
  try {
    await helper.start()
    qa.deepseek('enable','sk-test-'+randomUUID())
    await bridge()
    await anonymous()
    await routes()
    if (fixture) await engine()
    assert.deepEqual(qa.errors, [])
    fs.writeFileSync(path.join(evidence,'workbench.json'), JSON.stringify({ routes: 'A → B → A → B', engine: !!fixture, events }, null, 2))
    console.log('BD workbench OK', events.map(x => x.name).join(', '))
  } catch (e) {
    if (page) {
      await page.screenshot({ path: path.join(evidence, 'failure.png') })
      console.error((await page.locator('body').innerText()).slice(-400))
    }
    throw e
  } finally {
    local.close()
    await qa.close()
  }
}
main().catch(e => { console.error(e); process.exitCode = 1 })
