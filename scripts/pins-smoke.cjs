// node scripts/pins-smoke.cjs target/release [evidence directory]
// Only the Tauri invoke bridge is substituted. Hidden isolated core, genuine
// pin IPC, synthetic paste events and local in-memory rasters. No OS clipboard.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { createSession, delay } = require('./headless-workbench.cjs')

const qa = createSession(process.argv[2] || 'target/release')
const output = path.resolve(process.argv[3] || '.tools/pin-evidence')
fs.mkdirSync(output, { recursive: true })
process.env.TEMP = process.env.TMP = qa.dir

function exchange(scope, op, rgba) {
  const ep = JSON.parse(fs.readFileSync(path.join(qa.dir, 'pins-endpoint.json')))
  const request = Buffer.from(JSON.stringify({ scope, op, token: ep.token, anchor: [320, 230] }))
  const prefix = Buffer.alloc(4)
  prefix.writeUInt32LE(request.length)
  return new Promise((resolve, reject) => {
    const socket = net.connect(ep.port, '127.0.0.1')
    const parts = []
    let upload = rgba
    socket.on('connect', () => socket.write(Buffer.concat([prefix, request])))
    socket.setTimeout(3000, () => socket.destroy(new Error('Pin bridge timed out')))
    socket.on('error', reject)
    socket.on('data', (chunk) => {
      if (upload) {
        if (chunk[0] !== 1) return socket.destroy(new Error('Upload refused'))
        socket.write(upload)
        upload = undefined
        chunk = chunk.subarray(1)
      }
      parts.push(chunk)
    })
    socket.on('end', () => {
      try {
        const bytes = Buffer.concat(parts)
        const n = bytes.readUInt32LE(0)
        const reply = JSON.parse(bytes.subarray(4, n + 4).toString())
        if (reply.type === 'preview') {
          const size = Buffer.alloc(8)
          size.writeUInt32LE(reply.width)
          size.writeUInt32LE(reply.height, 4)
          reply.pixels = Buffer.concat([size, bytes.subarray(n + 4)]).toString('base64')
        }
        resolve(reply)
      } catch (e) { reject(e) }
    })
  })
}

async function bridge(page) {
  await page.exposeFunction('pinBridge', (cmd, args, headers) => {
    if (cmd === 'pins_request') return exchange(args.scope, args.op)
    if (cmd === 'pins_preview') return exchange(args.scope, { type: 'preview', id: args.id })
    assert.equal(cmd, 'pins_upload')
    return exchange(headers['x-pin-scope'], {
      type: 'stage', width: Number(headers['x-pin-width']), height: Number(headers['x-pin-height']),
    }, Buffer.from(args, 'base64'))
  })
  await page.evaluate(() => {
    const old = window.__TAURI_INTERNALS__.invoke
    window.__TAURI_INTERNALS__.invoke = async (cmd, args, options) => {
      if (!cmd.startsWith('pins_')) return old(cmd, args, options)
      if (cmd === 'pins_upload') {
        const data = []
        for (let i = 0; i < args.byteLength; i += 8192) {
          data.push(String.fromCharCode(...args.subarray(i, i + 8192)))
        }
        args = btoa(data.join(''))
      }
      const reply = await window.pinBridge(cmd, args, options?.headers)
      if (reply.type === 'error') throw reply.message
      if (reply.type === 'preview') return Uint8Array.from(atob(reply.pixels), c => c.charCodeAt(0)).buffer
      return reply.state ?? reply.image
    }
  })
}

async function pasteImage(page, width = 320, height = 134) {
  return page.evaluate(async ({ width, height }) => {
    const c = document.createElement('canvas')
    c.width = width
    c.height = height
    const g = c.getContext('2d')
    g.fillStyle = '#172635'
    g.fillRect(0,0,c.width,c.height)
    g.fillStyle = '#ffb06e'
    g.font = 'bold 18px Microsoft YaHei UI'
    g.fillText('装备对照 · 戒指', 18, 32)
    g.fillStyle = '#eeeae3'
    g.font = '16px Microsoft YaHei UI'
    g.fillText('现穿　+24% 闪电抗性', 18, 72)
    g.fillStyle = '#7dd6b9'
    g.fillText('候选　+32% 闪电抗性', 18, 104)
    const blob = await new Promise(resolve => c.toBlob(resolve, 'image/png'))
    const data = new DataTransfer()
    data.items.add(new File([blob], 'sample.png', { type: 'image/png' }))
    const suppressed = !document.querySelector('.pins-compose textarea').dispatchEvent(
      new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }),
    )
    if (!suppressed) throw new Error('Paste handler did not accept the synthetic image')
    return c.toDataURL().split(',')[1]
  }, { width, height })
}

// The native unit test records its own premultiplied DIB and exact physical
// coordinates. Present those pixels over a labeled synthetic background with
// the actual checklist fixture. This is not a capture of a running game.
async function composite(page, label = '') {
  const folder = path.join(output, label)
  const metadata = path.join(folder, 'hidden-native.json')
  if (!fs.existsSync(metadata)) return
  const { cards, reserved, width = 1366, height = 768 } = JSON.parse(fs.readFileSync(metadata))
  for (const card of cards) {
    assert.match(card.file, /^pin-\d+\.bgra$/)
    const bgra = fs.readFileSync(path.join(folder, card.file))
    assert.equal(bgra.length, card.rect[2] * card.rect[3] * 4)
    const rgba = Buffer.alloc(bgra.length)
    for (let i = 0; i < bgra.length; i += 4) {
      const a = bgra[i + 3]
      if (!a) continue
      for (let j = 0; j < 3; j++) rgba[i + j] = Math.min(255, Math.round(bgra[i + 2 - j] * 255 / a))
      rgba[i + 3] = Math.round(a * card.alpha / 255)
    }
    card.image = rgba.toString('base64')
  }
  const panel = fs.readFileSync(path.join(qa.dir, 'panel.bmp')).toString('base64')
  await page.setViewportSize({ width, height })
  await page.evaluate(async ({ cards, panel, reserved, label }) => {
    document.getElementById('evidence')?.remove()
    const stage = document.createElement('div')
    stage.id = 'evidence'
    stage.style.cssText = 'position:fixed;inset:0;z-index:9999;background:#283744;overflow:hidden'
    document.body.appendChild(stage)
    const scene = document.querySelector('.scene')?.cloneNode(true)
    if (scene) {
      scene.style.cssText = 'position:absolute;width:100%;height:100%;inset:0'
      scene.setAttribute('preserveAspectRatio', 'xMidYMid slice')
      stage.appendChild(scene)
    }
    const title = document.createElement('div')
    title.textContent = '篝火　·　原生贴屏自测　 /　隐藏窗口绘制结果，背景为示意'
    title.style.cssText = 'position:absolute;left:26px;top:26px;color:#eeeae3;font-size:15px'
    stage.appendChild(title)
    if (label) {
      for (const [caption, position] of [
        ['小地图预留区', 'right:0;top:0;width:24%;height:30%;border-bottom:1px dashed #ffcf9a82'],
        ['技能与生命预留区', 'left:0;bottom:0;width:100%;height:22%;border-top:1px dashed #ffcf9a82'],
      ]) {
        const zone = document.createElement('div')
        zone.textContent = caption
        zone.style.cssText = 'position:absolute;color:#fff7e9;opacity:.8;font-size:14px;line-height:1.5;padding:20px;text-align:right;' + position
        stage.appendChild(zone)
      }
    }
    function place(node, [x, y, width, height]) {
      node.style.cssText = 'position:absolute;left:' + x + 'px;top:' + y + 'px;width:' + width + 'px;height:' + height + 'px'
      stage.appendChild(node)
    }
    const checklist = new Image()
    checklist.src = 'data:image/bmp;base64,' + panel
    await checklist.decode()
    place(checklist, reserved)
    for (const { rect, image } of cards) {
      const canvas = document.createElement('canvas')
      canvas.width = rect[2]
      canvas.height = rect[3]
      const pixels = Uint8ClampedArray.from(atob(image), c => c.charCodeAt(0))
      canvas.getContext('2d').putImageData(new ImageData(pixels, canvas.width, canvas.height), 0, 0)
      place(canvas, rect)
    }
  }, { cards, panel, reserved, label })
  await page.screenshot({ path: path.join(folder, 'native-pins.png') })
  console.log('PASS: native hidden DIB samples + synthetic backdrop + real checklist fixture', label)
}

async function run() {
  await qa.start()
  qa.area('G2_4_1', '克斯')
  qa.dispatch({ type: 'say', value: '克斯有什么奖励？' })
  const page = await qa.open()
  await bridge(page)
  const snapshot = qa.status()
  const suffix = snapshot.chat ? [snapshot.chat.revision ?? 0] : []
  const scope = [snapshot.session, snapshot.campaign.profile, snapshot.campaign.revision, ...suffix].join(':')
  const pins = async () => (await exchange(scope, { type: 'list' })).state.items
  const button = (name) => page.getByRole('button', { name, exact: true })
  const openPins = async () => {
    const tools = button('设置与工具')
    if (!await button('图文贴屏').isVisible() && await tools.isVisible()) await tools.click()
    await button('图文贴屏').click()
  }
  const shot = async (name) => {
    const clipped = await page.evaluate(() => {
      const nodes = document.querySelectorAll('dialog, .pins-panel, .pins-tools, .pins-adjustments, .pins-panel button, .pins-panel select')
      return Array.from(nodes).filter(el => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
        .map(el => el.className || el.tagName)
    })
    assert.deepEqual(clipped, [])
    await page.mouse.move(1, 1)
    await delay(220)
    await page.screenshot({ path: path.join(output, name + '.png') })
  }
  await page.locator('.pins-quick').first().waitFor()
  const first = page.locator('[data-pin-source], .message').first()
  const snippet = await first.locator('p').evaluate((el) => {
    const range = document.createRange()
    range.setStart(el.firstChild, 0)
    range.setEnd(el.firstChild, Math.min(10, el.innerText.length))
    const sel = getSelection()
    sel.removeAllRanges()
    sel.addRange(range)
    return sel.toString().trim()
  })
  await first.locator('.pins-quick').click()
  await page.locator('.pins-feedback').filter({ hasText: '回到游戏可见' }).waitFor()
  assert.equal((await pins())[0].text, snippet)
  assert.equal((await pins())[0].style.y, 40)
  assert.equal((await pins())[0].style.automatic, true)
  console.log('PASS: selected message excerpt and quick-pin feedback')
  await openPins()
  const rows = page.locator('.pins-list li')
  await rows.first().waitFor()
  await button('删除贴条').click()
  await rows.first().waitFor({ state: 'detached' })
  const text = page.getByRole('textbox', { name: '贴屏文字' })
  for (const [width, height] of [[1366, 768], [1920, 1080]]) {
    await pasteImage(page, width, height)
    await page.locator('.pins-draft canvas').waitFor()
    const size = await page.locator('.pins-draft canvas').evaluate(c => [c.width, c.height])
    assert.deepEqual(size, width > 1600 ? [1600, 900] : [width, height])
    await page.locator('.pins-compose > .pins-tools > .primary').click()
    await page.locator('.pins-thumb canvas').waitFor({ timeout: 15000 })
    for (let i = 0; i < 30 && (await pins())[0].visibility !== 'visible'; i++) await delay(100)
    const screenshot = (await pins())[0]
    assert.equal(screenshot.style.y, 40)
    assert.equal(screenshot.style.automatic, true)
    assert.equal(screenshot.visibility, 'visible')
    await button('删除贴条').click()
    await rows.first().waitFor({ state: 'detached' })
    console.log('PASS: first right-side pin for a synthetic screenshot', width + 'x' + height, 'staged', size.join('x'))
  }
  await text.fill('下一件装备优先找\n① 闪电抗性　② 生命\n③ 攻击速度')
  await shot('compose')
  await page.getByRole('combobox', { name: '显示范围' }).selectOption('desktop')
  await button('位置、大小和时长').click()
  assert.equal(await page.getByRole('slider', { name: '垂直位置' }).inputValue(), '28')
  await page.getByRole('combobox', { name: '保留时长' }).selectOption('0')
  await page.getByRole('slider', { name: '垂直位置' }).fill('68')
  await page.getByRole('slider', { name: '缩放' }).fill('120')
  await page.getByRole('slider', { name: '不透明度' }).fill('75')
  await button('左侧').click()
  await shot('style-preview')
  await button('贴到左侧').click()
  await rows.first().waitFor()
  const item = (await pins())[0]
  assert.deepEqual(item.style, { side: 'left', y: 68, scale: 120, opacity: 75, desktop: true, minutes: 0 })
  assert.equal(item.remaining, null)
  const png = await pasteImage(page)
  await page.locator('.pins-draft canvas').waitFor()
  await page.locator('.pins-compose > .pins-tools > .primary').click()
  await page.locator('.pins-thumb canvas').waitFor()
  assert.equal((await pins())[0].style.desktop, false)
  assert.equal((await pins())[0].style.minutes, 15)
  await shot('manage')
  console.log('PASS: pasted local image, real byte IPC, thumbnail, default privacy and adjusted text pins')

  await button('调整贴条').first().click()
  await page.locator('.pins-editor select').last().selectOption('desktop')
  await page.locator('.pins-editor').getByRole('slider', { name: '缩放' }).fill('135')
  await button('应用').click()
  await page.locator('.pins-editor').waitFor({ state: 'hidden' })
  assert.equal((await pins())[0].style.scale, 135)
  await button('收起贴条').first().click()
  await button('重新展开').first().waitFor()
  assert.equal((await pins())[0].visibility, 'hidden')
  await button('重新展开').click()
  await button('重新展开').waitFor({ state: 'hidden' })
  await button('全部收起').click()
  await button('重新展开').nth(1).waitFor()
  assert((await pins()).every((p) => p.visibility === 'hidden'))
  await button('关闭图文贴屏').click()
  await openPins()
  await button('重新展开').nth(1).waitFor()
  await page.setViewportSize({ width: 890, height: 630 })
  await shot('compact')
  console.log('PASS: edit, collapse, restore and reopen with small-window layout')

  await page.setViewportSize({ width: 440, height: 460 })
  await text.fill('先补火焰抗性，再看攻速。')
  await button('位置、大小和时长').click()
  const preview = page.locator('.pins-sample')
  const box = await preview.boundingBox()
  const card = await preview.locator('div').boundingBox()
  await page.mouse.move(card.x + card.width / 2, card.y + card.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width * 0.43, box.y + box.height * 0.65, { steps: 5 })
  await page.mouse.up()
  const horizontal = page.getByRole('slider', { name: '水平位置' })
  assert(Number(await horizontal.inputValue()) > 0 && Number(await horizontal.inputValue()) < 100)
  await horizontal.fill('42')
  await page.getByRole('slider', { name: '垂直位置' }).fill('74')
  await shot('small-preview')
  await button('贴到这里').click()
  await rows.nth(2).waitFor()
  assert.equal((await pins())[0].style.x, 42)
  assert.equal((await pins())[0].style.y, 74)
  await button('删除贴条').first().click()
  await rows.nth(2).waitFor({ state: 'detached' })
  await button('调整贴条').first().click()
  await page.locator('.pins-editor').getByRole('slider', { name: '水平位置' }).fill('58')
  await button('应用').click()
  await page.locator('.pins-editor').waitFor({ state: 'hidden' })
  assert.equal((await pins())[0].style.x, 58)
  console.log('PASS: 440x460 preview pointer drag, keyboard controls, arbitrary horizontal anchor and modifying an older pin')
  await page.setViewportSize({ width: 890, height: 630 })
  const file = page.locator('.pins-compose input[type=file]')
  await file.setInputFiles({ name: 'unsafe.svg', mimeType: 'image/svg+xml', buffer: Buffer.from('<svg/>') })
  await page.getByRole('alert').filter({ hasText: 'PNG' }).waitFor()
  await file.setInputFiles({ name: 'check.png', mimeType: 'image/png', buffer: Buffer.from(png, 'base64') })
  await page.locator('.pins-draft canvas').waitFor()
  await page.locator('.pins-compose > .pins-tools > .primary').click()
  await rows.nth(2).waitFor()
  await page.locator('.pins-panel').evaluate((node) => {
    const data = new DataTransfer()
    data.setData('text/plain', '先看闪电抗性')
    node.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  })
  assert.equal(await text.inputValue(), '先看闪电抗性')
  await text.press('Control+Enter')
  await rows.nth(3).waitFor()
  assert.equal((await pins())[0].text, '先看闪电抗性')
  const longText = '一整行确定可见的文字与数值 12345。\n'.repeat(28).trim()
  await text.fill(longText)
  await text.press('Control+Enter')
  await rows.nth(4).waitFor()
  await rows.first().getByText('已省略长文', { exact: false }).waitFor()
  await rows.first().locator('summary').click()
  assert.equal(await rows.first().locator('.pins-full > div').textContent(), longText)
  await text.fill('sk-example-test-only')
  await page.getByRole('alert').filter({ hasText: '疑似密钥' }).waitFor()
  assert.equal(await text.inputValue(), '')
  console.log('PASS: long-text disclosure, full text preserved and credential-like input rejected')
  const safe = JSON.stringify(qa.status())
  assert(!safe.includes('先看闪电抗性') && !safe.includes('下一件装备优先找'))
  assert(!fs.readdirSync(qa.dir).some(file => /^pins?-/.test(file) && file !== 'pins-endpoint.json'))
  await text.fill('这份草稿不能留在新会话')
  qa.dispatch({ type: 'reset' })
  await page.waitForFunction(() => document.querySelector('.pins-compose textarea')?.value === '')
  await rows.first().waitFor({ state: 'detached' })
  const stale = await exchange(scope, { type: 'list' })
  assert.equal(stale.type, 'error')
  assert.deepEqual(qa.errors, [])
  console.log('PASS: selected file, invalid SVG rejection, synthetic plain paste, reset and stale-scope rejection')
  await button('关闭图文贴屏').click()
  await composite(page)
  await composite(page, 'voice-item')
  await composite(page, 'voice-kept')
  await composite(page, 'voice-next')
  await composite(page, 'voice-goals')
  for (const label of ['voice-1280x720','voice-1366x768','voice-1920x1080','voice-2560x1440']) {
    await composite(page, label)
  }
  assert.deepEqual(qa.errors, [])
}

run().catch((error) => {
  console.error(error)
  process.exitCode = 1
}).finally(() => qa.close())
