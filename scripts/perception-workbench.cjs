// node scripts/perception-workbench.cjs target/debug [evidence directory]
// Hidden, isolated daemon and headless Edge only. A second local page is the
// synthetic "game": capture its rectangle, never the user's monitor or clipboard.
const { createSession, delay } = require('./headless-workbench.cjs')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')

const qa = createSession(process.argv[2] || 'target/debug')
const dir = path.resolve(process.argv[3] || '.tools/perception-evidence')
fs.mkdirSync(dir, { recursive: true })
process.env.TEMP = process.env.TMP = qa.dir
const traces = []
const uploads = []
const armour = [
  '物品类别: 靴子', '稀有度: 稀有', '霜影 步伐', '铁鳞长靴', '--------',
  '品质: +20%', '护甲: 115', '--------', '物品等级: 81', '--------',
  '{ 前缀属性 "测试" (等阶：2) — 速度 }', '移动速度提高 30%',
  '{ 后缀属性 "测试" (等阶：3) — 火焰 }', '火焰抗性 +37 (36-40)%',
  '{ 前缀属性 "测试" (等阶：4) — 生命 }', '+90 最大生命',
  '备注: ~price 75 divine', '账号: 测试玩家不可泄漏',
].join('\r\n')
const offer = armour.replace('霜影 步伐', '林间 疾行').replace('+90', '+112')
  .replace('30%', '25%').replace('+37 (36-40)', '+41 (41-45)')

function ipc(scope, op, pins = false, upload) {
  const ep = JSON.parse(fs.readFileSync(path.join(qa.dir, pins ? 'pins-endpoint.json' : 'endpoint.json')))
  const body = { token: ep.token, scope, ...(pins ? { op, anchor: null } : { perception: op }) }
  const bytes = Buffer.from(JSON.stringify(body) + (pins ? '' : '\n'))
  const len = Buffer.alloc(4)
  len.writeUInt32LE(bytes.length)
  return new Promise((resolve, reject) => {
    const socket = net.connect(ep.port, '127.0.0.1')
    socket.setTimeout(4000, () => socket.destroy(new Error('isolated IPC timed out')))
    socket.on('error', reject)
    socket.on('connect', () => socket.write(pins ? Buffer.concat([len, bytes]) : bytes))
    const parts = []
    socket.on('data', chunk => {
      if (upload) {
        if (chunk[0] !== 1) return socket.destroy(new Error('pin rejected'))
        socket.write(upload)
        upload = undefined
        chunk = chunk.subarray(1)
      }
      parts.push(chunk)
    })
    socket.on('end', () => {
      try {
        const buf = Buffer.concat(parts)
        if (!pins) return resolve(JSON.parse(buf.toString()))
        const size = buf.readUInt32LE(0)
        const reply = JSON.parse(buf.subarray(4, 4 + size).toString())
        if (reply.type === 'preview') reply.pixels = buf.subarray(4 + size)
        resolve(reply)
      } catch (e) { reject(e) }
    })
  })
}

async function bridge(page) {
  await page.exposeFunction('perceptionBridge', (cmd, args, headers) => {
    if (cmd === 'perception_request') {
      traces.push(args.op)
      return ipc(args.scope, args.op)
    }
    if (cmd === 'pins_request') return ipc(args.scope, args.op, true)
    assert.equal(cmd, 'pins_upload')
    const width = Number(headers['x-pin-width']), height = Number(headers['x-pin-height'])
    const pixels = Buffer.from(args, 'base64')
    assert.equal(pixels.length, width * height * 4)
    uploads.push({ width, height, pixels })
    return ipc(headers['x-pin-scope'], { type: 'stage', width, height }, true, pixels)
  })
  await page.evaluate(() => {
    const old = window.__TAURI_INTERNALS__.invoke
    window.__TAURI_INTERNALS__.invoke = async (cmd, args, options) => {
      if (cmd === 'perception_request') return window.perceptionBridge(cmd, args)
      if (cmd !== 'pins_upload' && cmd !== 'pins_request') return old(cmd, args, options)
      if (cmd === 'pins_upload') {
        const raw = []
        for (let i = 0; i < args.byteLength; i += 8192) raw.push(String.fromCharCode(...args.subarray(i, i + 8192)))
        args = btoa(raw.join(''))
      }
      const r = await window.perceptionBridge(cmd, args, options?.headers)
      if (r.type === 'error') throw r.message
      return r.state ?? r.image
    }
  })
}

// Illustrate UI states that require a real foreground game. Only this final
// section mocks Tauri replies. It does not enable input in the isolated daemon.
async function simulatedForeground(page, panel, button, shot) {
  await page.keyboard.press('Escape')
  await page.evaluate(() => {
    const old = window.__TAURI_INTERNALS__.invoke
    const mock = window.mockGame = { quick:false, signal:null, claims:0, snips:0 }
    window.__TAURI_INTERNALS__.invoke = async (cmd, args, options) => {
      if (cmd !== 'perception_request') return old(cmd, args, options)
      const op = args.op
      const result = { available:true, shortcut:true, remainingMs:0 }
      if (op.type === 'quick') {
        mock.quick = op.enabled
        mock.signal = null
      } else if (op.type === 'look') {
        mock.snips++
        mock.signal = { id:705, source:'snip' }
      } else if (op.type === 'claim') {
        if (!mock.quick || mock.signal?.id !== op.id) throw new Error('wrong simulated receipt')
        mock.claims++
        mock.signal = null
        result.receipts = ['林影', '夜雨', '流光'].map((name, index) => ({
          id:701+index, remainingMs:102000+index*2000,
          item: {
            category:'靴子', rarity:'稀有', names:[name, '铁鳞长靴'],
            fields:['物品等级：53', '移动速度提高 30%', '+90 最大生命', '火焰抗性 +37 (36-40)%'],
          },
          defaults:['移动速度提高 30%', '最大生命 90', '火焰抗性 37%'],
        }))
      } else if (op.type !== 'status') throw new Error('unexpected mocked operation')
      return { ...result, quick:mock.quick, signal:mock.signal }
    }
  })
  await button('截图与装备').click()
  const quick = panel.getByRole('switch',{ name:'本局快速交付装备' })
  await quick.waitFor()
  assert.equal(await quick.getAttribute('aria-checked'), 'false')
  await quick.click()
  await panel.getByText(/只读取这一次/).waitFor()
  await shot('07-simulated-opt-in')
  await page.keyboard.press('Escape')
  await page.evaluate(() => { window.mockGame.signal = { id:703, source:'item' } })
  await button('截图与装备').click()
  await panel.getByText('流光', {exact:true}).waitFor()
  assert.equal(await panel.getByRole('button', { name:/^候选 / }).count(), 3)
  assert.equal(await panel.getByText('还没指定').count(),1)
  assert.equal(await button('候选 3 流光').getAttribute('aria-pressed'), 'true')
  await shot('08-simulated-queue')
  await page.keyboard.press('Escape')
  await page.evaluate(() => { window.mockGame.signal = { id:704, source:'rejected' } })
  await button('截图与装备').click()
  await panel.getByRole('alert').waitFor()
  assert.equal(await panel.getByText('流光',{exact:true}).count(),0)
  assert.equal(await page.evaluate(() => window.mockGame.snips),0)
  await shot('09-simulated-rejection')
  await button('系统框选').click()
  await panel.getByText(/按 Esc 取消框选/).waitFor()
  assert.equal(await page.evaluate(() => window.mockGame.snips),1)
  assert.equal(await page.evaluate(() => window.mockGame.claims),1)
  await shot('10-simulated-snip')
  await quick.click()
  await panel.getByText('已关闭并清空材料。').waitFor()
  assert.equal(await panel.getByText(/查看已有装备/).count(),0)
  console.log('PASS simulated UI only: opt-in, three queued receipts, safe rejection, picker prompt and disabled clearance')
}

async function paste(node, text, image) {
  return node.evaluate((target, { text, image }) => {
    const dt = new DataTransfer()
    if (image) dt.items.add(new File([Uint8Array.from(atob(image), c => c.charCodeAt(0))], 'test.png', {type:'image/png'}))
    else dt.setData('text/plain', text)
    return !target.dispatchEvent(new ClipboardEvent('paste', { clipboardData:dt, bubbles:true, cancelable:true }))
  }, { text, image })
}

async function fixture(page) {
  const fake = await page.context().browser().newPage()
  await fake.route('**/*', route => route.abort())
  await fake.setViewportSize({ width:640, height:360 })
  await fake.setContent('<body style="margin:0;background:#4a2546"><section style="position:absolute;left:90px;top:58px;width:360px;height:160px;background:#152c34;color:#eeeae3;font:16px Microsoft YaHei UI">' +
    '<div style="padding:26px 36px"><b style="color:#ffb06e">合成样例　·　霜影 步伐</b>' +
    '<p>移动速度提高 30%</p><p>火焰抗性 +37%　　最大生命 90</p></div></section></body>')
  const png = await fake.locator('section').screenshot({ path:path.join(dir,'source.png') })
  await fake.close()
  return png
}

async function run() {
  await qa.start()
  const page = await qa.open({width:1000,height:720})
  await bridge(page)
  const snap = qa.status()
  const scope = [snap.session,snap.campaign.profile,snap.campaign.revision,...(snap.chat ? [snap.chat.revision ?? 0] : [])].join(':')
  const button = name => page.getByRole('button', { name, exact:true })
  const panel = page.locator('.perception')
  const input = page.getByLabel('和篝火说话', {exact:true})
  const pins = async () => (await ipc(scope, {type:'list'}, true)).state.items
  const shot = async name => {
    await page.mouse.move(1,1)
    await delay(180)
    const over = await page.locator('dialog, .perception, .perception button, .perception-slot, .perception-frame').evaluateAll(
      nodes => nodes.filter(n => n.clientWidth && n.scrollWidth > n.clientWidth+1).map(n => n.className))
    assert.deepEqual(over, [])
    await page.locator('dialog:has(.perception)').screenshot({ path:path.join(dir,name+'.png') })
  }
  await input.waitFor()
  assert.equal(await paste(input, '普通聊天不应被截获'), false)
  assert.equal((await ipc(scope,{type:'status'})).available, false)
  assert.ok((await ipc(scope,{type:'look'})).error)
  assert.ok((await ipc(scope,{type:'quick',enabled:true})).error)
  assert.ok((await ipc(scope+'-other',{type:'status'})).error)
  await button('截图与装备').click()
  await page.getByText('当前仅支持手动导入。', {exact:false}).waitFor()
  await shot('01-entry')
  await page.keyboard.press('Escape')
  await input.fill('保留这份草稿')
  assert.equal(await paste(input, armour), true)
  await button('设为现穿').waitFor()
  assert.equal(await button('用于提问').isDisabled(),true)
  assert.equal(await input.inputValue(),'保留这份草稿')
  assert.equal(await panel.getByText('还没指定').count(),1)
  await shot('02-candidate')
  await button('设为现穿').click()
  await page.keyboard.press('Escape')
  await input.fill('')
  await paste(input, offer)
  await panel.getByText('+22', {exact:true}).waitFor()
  await panel.getByText('-5 个百分点', {exact:true}).waitFor()
  const choices = panel.getByRole('button', { name:/^选择属性/ })
  for(let i=0;i<3;i++) await choices.nth(i).click()
  await panel.getByText('已选 3 / 3 条').waitFor()
  await shot('03-comparison')
  assert.match((await ipc(scope,{type:'read_item'})).hint,/林间/)
  await button('贴出所选').click()
  await panel.getByText('已贴到右侧，回到游戏可见。').waitFor()
  const gearPin = (await pins())[0].text
  assert.match(gearPin,/现穿.*\n候选.*\n移动速度提高 30% → 25%/)
  assert.doesNotMatch(gearPin,/账号|75 divine|~price/)
  await button('用于提问').click()
  assert.match(await input.inputValue(),/90 → 112/)
  assert.doesNotMatch(JSON.stringify(qa.status()),/林间|霜影|75 divine|不可泄漏/)
  assert.doesNotMatch(JSON.stringify(traces),/后缀属性|不可泄漏|~price/)
  await input.fill('')
  await paste(input, offer.replace('林间 疾行','霞光').replace('铁鳞长靴','羽毛鞋'))
  await panel.getByText('基底不同或待核对，只并列显示。').waitFor()
  await paste(panel, offer.replace('林间 疾行','第三件'))
  await panel.getByText('第三件').waitFor()
  await button('候选 1 林间 疾行').click()
  await panel.getByText('+22',{exact:true}).waitFor()
  await page.setViewportSize({width:440,height:460})
  await shot('04-small')
  await page.setViewportSize({width:1000,height:720})
  await button('清空全部材料').click()
  await panel.getByText('已清空本次材料。').waitFor()
  assert.ok((await ipc(scope,{type:'read_item'})).error)
  await paste(panel,'和装备无关的私密文本')
  await panel.getByRole('alert').waitFor()
  assert.doesNotMatch(JSON.stringify(traces),/私密文本/)
  await page.keyboard.press('Escape')
  console.log('PASS manual item, price accuracy, draft protection, click-to-equip, multiple candidates, selected rows, private pin and clear')

  const png = await fixture(page)
  await paste(input,null,png.toString('base64'))
  const canvas = page.getByRole('img',{name:'截图预览'})
  await canvas.waitFor()
  await shot('05-preview')
  const box = await canvas.boundingBox()
  await page.mouse.move(box.x+box.width-26,box.y+box.height-14)
  await page.mouse.down()
  await page.mouse.move(box.x+20,box.y+10,{steps:5})
  await page.mouse.up()
  await button('贴出选区').waitFor()
  assert.equal(uploads.length,0)
  await shot('06-crop')
  await button('贴出选区').click()
  await panel.getByText('已贴到右侧，回到游戏可见。').waitFor()
  assert.equal(uploads.length,1)
  assert.ok(uploads[0].width<360 && uploads[0].height<160)
  const imagePin = (await pins()).find(item=>!item.text)
  assert.ok(imagePin && !imagePin.style.desktop)
  const preview = await ipc(scope,{type:'preview',id:imagePin.id},true)
  assert.equal(preview.width,uploads[0].width)
  assert.equal(preview.height,uploads[0].height)
  assert.deepEqual(preview.pixels,uploads[0].pixels)
  await button('恢复整张').click()
  await button('贴出整张').waitFor()
  const file = panel.locator('input[type=file]')
  await file.setInputFiles({name:'bad.png',mimeType:'image/png',buffer:Buffer.from('not an image')})
  await panel.getByRole('alert').waitFor()
  assert.equal(await canvas.count(),0)
  await file.setInputFiles({name:'fixture.png',mimeType:'image/png',buffer:png})
  await canvas.waitFor()
  await page.evaluate(() => { const original = Date.now; Date.now = () => original() + 122000; window.dispatchEvent(new Event('focus')) })
  await panel.getByText('本次材料已过期，请重新粘贴。').waitFor()
  assert.equal(await canvas.count(),0)
  assert.equal(uploads.length,1)
  console.log('PASS synthetic page snip, manual PNG paste/picker, reverse drag, actual cropped RGBA via pin daemon, pixel parity, invalid files, expiry')
  await paste(panel, armour)
  await button('设为现穿').waitFor()
  await page.keyboard.press('Escape')
  qa.dispatch({type:'reset'})
  await delay(1100)
  assert.ok((await ipc(scope,{type:'read_item'})).error)
  await button('截图与装备').click()
  await panel.locator('.perception-empty').waitFor()
  assert.equal(await panel.getByText('霜影 步伐').count(),0)
  assert.deepEqual(qa.errors,[])
  console.log('PASS scope reset; no clipboard, user desktop, game, microphone, model or remote connection. Evidence:',dir)
  await simulatedForeground(page,panel,button,shot)
  assert.deepEqual(qa.errors,[])
}
run().catch(e=>{console.error(e);process.exitCode=1}).finally(()=>qa.close())
