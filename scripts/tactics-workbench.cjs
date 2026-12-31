// node scripts/tactics-workbench.cjs target/debug
// Synthetic log, isolated daemon and headless Edge only. The browser bridge
// below forwards typed tactics operations to the real authenticated endpoint.
const assert = require('node:assert/strict')
const net = require('node:net')
const fs = require('node:fs')
const path = require('node:path')
const { createSession, delay } = require('./headless-workbench.cjs')
const qa = createSession(process.argv[2] || 'target/debug')
const output = path.resolve(process.argv[3] || '.tools/tactics-qa')
fs.mkdirSync(output, { recursive: true })
process.env.TEMP = process.env.TMP = qa.dir

function send({ scope, op }) {
  const { port, token } = JSON.parse(fs.readFileSync(path.join(qa.dir, 'endpoint.json')))
  const line = JSON.stringify({ token, scope, tactics: op }) + '\n'
  assert(Buffer.byteLength(line) < 4096)
  assert(!line.includes('base64') && !line.includes('pixel') && !line.includes('ticket'))
  return new Promise((resolve, reject) => {
    const socket = net.connect(port, '127.0.0.1')
    socket.setTimeout(3000, () => socket.destroy(new Error('tactics timed out')))
    socket.once('connect', () => socket.write(line))
    socket.on('error', reject)
    let text = ''
    socket.setEncoding('utf8')
    socket.on('data', chunk => { text += chunk })
    socket.on('end', () => {
      try {
        const response = JSON.parse(text)
        if (response.Err) reject(new Error(response.Err))
        else resolve(response.Ok)
      } catch (e) { reject(e) }
    })
  })
}

async function checkCrop() {
  const ts = require('typescript')
  const source = fs.readFileSync('src/features/tactics/crop.ts', 'utf8')
  const js = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022,
    module: ts.ModuleKind.CommonJS } }).outputText
  const out = {}
  const clock = { now: () => now }
  let now = 1
  class ImageData { width = 1; height = 1; data = new Uint8ClampedArray(4) }
  const pixels = new ImageData()
  require('node:vm').runInNewContext(js, {
    exports: out, crypto: require('node:crypto').webcrypto, ImageData, Date: clock, setTimeout() {},
    require(name) {
      assert.equal(name, './api')
      return { request: async () => ({ scene: 7, context: 'manual' }) }
    },
  })
  const stage = () => out.stageTacticsCrop('a', pixels, 200000)
  const first = await stage()
  assert.equal(first.until, 120001)
  assert.equal(out.takeTacticsCrop('a',7,first).pixels, pixels)
  assert.equal(out.takeTacticsCrop('a',7,first), undefined)
  assert.equal(out.takeTacticsCrop('b',7,await stage()), undefined)
  assert.equal(out.takeTacticsCrop('a',8,await stage()), undefined)
  const late = await stage()
  now += 5000
  assert.equal(out.takeTacticsCrop('a',7,late), undefined)
  await assert.rejects(out.stageTacticsCrop('a',pixels,now-1))
  console.log('PASS · crop capability bound to time, scene and scope, consumed once')
}

async function run() {
  await checkCrop()
  await qa.start()
  qa.area('G2_4_1', '克斯')
  qa.dispatch({ type: 'say', value: '克斯有什么奖励？' })
  const page = await qa.open({ width: 440, height: 460 })
  await page.exposeFunction('tacticsBridge', send)
  await page.evaluate(() => {
    const original = window.__TAURI_INTERNALS__.invoke
    window.__TAURI_INTERNALS__.invoke = (cmd, args) => cmd === 'tactics_request'
      ? window.tacticsBridge(args) : original(cmd,args)
  })
  const button = name => page.getByRole('button', { name, exact: true })
  const shot = async label => {
    await page.mouse.move(1, 1)
    await delay(150)
    await page.screenshot({ path: path.join(output, label + '.png') })
    const over = await page.evaluate(() => [...document.querySelectorAll(
      'dialog, .tactics, .tactics button, .tac-row, .tac-tools, .tac-editor'
    )].filter(x => x.clientWidth && x.scrollWidth > x.clientWidth + 1).map(x => x.className))
    assert.deepEqual(over, [])
  }
  const advice = part => page.locator('.tac-advice').filter({ hasText: part }).waitFor()
  const map = page.getByLabel('选择战场')
  const confirm = button('确认出阵并已开战')
  const pair = page.locator('.tac-pair')
  await button('设置与工具').click()
  await button('赛季战术').click()
  await map.waitFor()
  assert.equal(await map.locator('optgroup option').count(), 22)
  assert.equal(await map.inputValue(), '')
  await shot('empty')
  await map.selectOption('不祥村庄')
  await pair.waitFor()
  assert.equal(await page.locator('.marked').count(), 0)
  assert(await button('进战场后再核对').isDisabled())
  await pair.click()
  await button('野兽').click()
  await advice('少带野兽')
  await shot('manual')
  qa.area('Conquerors_Picts_Village', '不祥村庄', 44)
  await page.getByText('当前战场', { exact: true }).waitFor()
  assert.equal(await map.inputValue(), '不祥村庄')
  assert.equal(await page.locator('.marked').count(), 0)
  assert(await confirm.isDisabled())
  await shot('unverified')
  await pair.click()
  await button('野兽').click()
  await advice('少带野兽')
  await page.getByLabel('能上场且资源足够的替补').selectOption('ezomyte')
  await advice('艾兹麦士兵')
  await shot('narrow')
  await page.setViewportSize({ width: 680, height: 620 })
  await shot('medium')
  const image = await page.evaluate(() => {
    const canvas = document.createElement('canvas')
    canvas.width = 430
    canvas.height = 220
    const ctx = canvas.getContext('2d')
    ctx.fillStyle = '#392c23'
    ctx.fillRect(0,0,430,220)
    ctx.fillStyle = '#ffb06e'
    ctx.font = '23px sans-serif'
    ctx.fillText('合成阵容 · 仅供对照', 30, 38)
    ctx.fillText('II       —        25         34        —', 30, 105)
    ctx.fillText(' I        —         —          —        —', 30, 172)
    return canvas.toDataURL().split(',')[1]
  })
  await page.locator('.tactics input[type=file]').setInputFiles({
    name: 'test.png', mimeType: 'image/png', buffer: Buffer.from(image, 'base64'),
  })
  await page.locator('.tactics canvas').waitFor()
  await shot('compare')
  await page.setViewportSize({ width: 440, height: 460 })
  await button('移除裁图').click()
  await confirm.click()
  await advice('后排中间两队射手')
  await page.getByText(/已开战 · 已贴出/).waitFor()
  await shot('battle')
  await button('后排第2列 密教射手 25').click()
  await advice('重新核对')
  await shot('editor')
  await button('移除敌兵').click()
  await confirm.click()
  await advice('后排第3列密教射手（34）')
  await button('人类').click()
  await button('野兽').click()
  await confirm.click()
  await advice('支援')
  assert(!(await page.locator('.tac-advice').innerText()).includes('野兽'))
  await button('撤回').click()
  await advice('失效')
  await button('重新核对本场').click()
  await advice('支援')
  await button('结束本场并清空').click()
  await pair.waitFor()
  assert.equal(await page.locator('.marked').count(), 0)
  qa.area('Conquerors_Picts_Village2', '不祥村庄', 45)
  await delay(1500)
  await pair.click()
  await button('野兽').click()
  await confirm.click()
  await advice('后排中间两队射手')
  qa.area('G3_town','金字塔营地',44)
  await page.getByText('主城 · 战前预览', {exact:true}).waitFor()
  assert.equal(await map.inputValue(), '')
  assert.equal(await page.locator('.tac-advice').count(), 0)
  assert.equal(await button('主城与战场快捷提示').getAttribute('aria-pressed'),'true')
  await button('主城与战场快捷提示').click()
  await page.locator('.tac-tools [aria-pressed=false]').waitFor()
  await button('主城与战场快捷提示').click()
  await page.locator('.tac-tools [aria-pressed=true]').waitFor()
  await map.selectOption('不祥村庄')
  await pair.click()
  await button('野兽').click()
  await advice('少带野兽')
  await shot('town-prep')
  qa.area('Conquerors_Picts_Village','不祥村庄',44)
  await page.getByText('当前战场',{exact:true}).waitFor()
  await page.getByText(/回游戏按 Ctrl\+Shift\+T 确认/).waitFor()
  await advice('少带野兽')
  await shot('from-town')
  qa.area('Conquerors_Picts_Village2','不祥村庄',45)
  await pair.waitFor()
  assert.equal(await page.locator('.marked').count(),0)
  await button('战术依据与使用说明').click()
  const toggle = page.getByRole('switch',{name:/游戏内快捷键/})
  await toggle.click()
  await page.getByRole('switch',{name:/游戏内快捷键.*关闭/}).waitFor()
  assert(await button('主城与战场快捷提示').isDisabled())
  await button('战术依据与使用说明').click()
  assert.deepEqual(qa.errors, [])
  console.log('PASS · 22 candidates, 2 village IDs, manual correction, 440×460 and 680×620, local crop, prep, combat, retract, town')
  await button('关闭赛季战术').click()
  qa.area('G2_4_1', '克斯')
  await delay(1500)
  for (const label of ['town','preflight','armed','battle']) await hud(page,label)
}

// Optional evidence from the hidden native renderer. Blend its own pixel
// buffers and checklist test fixture onto a plain, clearly marked canvas.
async function hud(page,label) {
  const folder = path.join(output,label)
  const file = path.join(folder,'hidden-native.json')
  if (!fs.existsSync(file)) return
  const {cards,reserved,width,height} = JSON.parse(fs.readFileSync(file))
  for (const card of cards) {
    assert.match(card.file,/^pin-\d+\.bgra$/)
    card.bytes = fs.readFileSync(path.join(folder,card.file)).toString('base64')
  }
  const panel = fs.readFileSync(path.join(qa.dir,'panel.bmp')).toString('base64')
  await page.setViewportSize({width,height})
  await page.evaluate(async ({cards,reserved,panel,width,height,label}) => {
    const canvas = document.createElement('canvas')
    canvas.width = width
    canvas.height = height
    canvas.style.cssText = 'position:fixed;inset:0;z-index:9999'
    document.body.appendChild(canvas)
    const ctx = canvas.getContext('2d')
    ctx.fillStyle = '#293844'
    ctx.fillRect(0,0,width,height)
    ctx.fillStyle = '#eeeae3'
    ctx.font = '16px sans-serif'
    ctx.fillText('篝火  /  隐藏窗口实测  ·  合成背景与清单样例',28,36)
    const fixture = new Image()
    fixture.src = 'data:image/bmp;base64,' + panel
    await fixture.decode()
    const scale = Math.min(reserved[2] / fixture.width, reserved[3] / fixture.height)
    if (label !== 'town') ctx.drawImage(fixture,reserved[0],reserved[1],fixture.width*scale,fixture.height*scale)
    for (const {rect,bytes,alpha} of cards) {
      const [x,y,w,h] = rect
      const temp = document.createElement('canvas')
      temp.width = w
      temp.height = h
      const pixels = Uint8ClampedArray.from(atob(bytes),s=>s.charCodeAt(0))
      const out = new ImageData(w,h)
      for (let i=0;i<pixels.length;i+=4) {
        const a = pixels[i+3]
        if (!a) continue
        for (let k=0;k<3;k++) out.data[i+k] = pixels[i+2-k]*255/a
        out.data[i+3] = a*alpha/255
      }
      temp.getContext('2d').putImageData(out,0,0)
      ctx.drawImage(temp,x,y)
    }
  },{cards,reserved,panel,width,height,label})
  await page.screenshot({path:path.join(folder,'native.png')})
  console.log('PASS · native DIB evidence',label)
}

run().catch(e => { console.error(e); process.exitCode = 1 }).finally(()=>qa.close())
