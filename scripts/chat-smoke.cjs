// node scripts/chat-smoke.cjs target/release [screenshot directory]
// Real isolated daemon and React build. Only synthetic text, loopback models
// and an in-memory writeText stub. No system clipboard, game or real key.
const { createSession, delay } = require('./headless-workbench.cjs')
const { randomUUID } = require('node:crypto')
const assert = require('node:assert/strict')
const http = require('node:http')
const fs = require('node:fs')
const path = require('node:path')

const calls = []
let stall = false
const server = http.createServer(async (req, res) => {
  const chunks = []
  for await (const c of req) chunks.push(c)
  const messages = JSON.parse(Buffer.concat(chunks)).messages
  calls.push(messages.slice(1).map(m => m.content))
  if (stall) return
  const message = { content: '模拟回答' + calls.length }
  res.end(JSON.stringify(req.url === '/api/chat'
    ? { message, done: true, done_reason: 'stop', prompt_eval_count: 8, eval_count: 5 }
    : { choices: [{ message, finish_reason: 'stop' }], usage: { prompt_tokens: 8, completion_tokens: 5, total_tokens: 13 } }))
})

async function until(predicate) {
  for (let i = 0; i < 55; i++) {
    if (predicate()) return
    await delay(120)
  }
  assert.fail('timed out waiting for isolated model')
}

async function run() {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  const port = server.address().port
  process.env.CAMPFIRE_OLLAMA_TEST_PORT = String(port)
  const qa = createSession(process.argv[2], port)
  const dispatch = (type, value) => qa.dispatch({ type, value })
  const op = (operation, revision = qa.status().chat.revision) => dispatch('chat', { revision, operation })
  const open = id => op({ op: 'open', id })
  const next = () => op({ op: 'new' }).chat.active
  const find = text => op({ op: 'find', text }).chat.results
  const key = () => 'sk-test-' + randomUUID()
  const ask = async text => {
    const n = calls.length
    op({ op: 'say', text })
    await until(() => calls.length === n + 1 && !qa.status().thinking)
    assert.equal(calls.at(-1).at(-1), text)
    return calls.at(-1)
  }
  const output = process.argv[3] || qa.dir
  fs.mkdirSync(output, { recursive: true })
  try {
    await qa.start()
    const page = await qa.open({ width: 440, height: 460 })
    const button = name => page.getByRole('button', { name, exact: true })
    const input = page.getByRole('textbox', { name: '和篝火说话' })
    const shot = async name => {
      await page.mouse.move(2, 2)
      await delay(230)
      assert.deepEqual(await page.evaluate(() => Array.from(document.querySelectorAll(
        'header, main, .entry, button, .shortcuts, .chat, dialog[open], .chat-hits, .tool-list, .zone-detail, .profile-form'
      )).filter(n => n.clientWidth && n.scrollWidth > n.clientWidth + 1).map(n => n.className)), [])
      await page.screenshot({ path: path.join(output, name + '.png') })
    }
    await page.evaluate(() => {
      Object.defineProperty(navigator, 'clipboard', { value: { writeText: async text => { window.copied = text } } })
    })
    await page.getByText('等待区域记录', { exact: true }).waitFor()
    await shot('no-game')
    qa.area('G4_8b', '阿拉斯塔', 52)
    await page.getByText('阿拉斯塔', { exact: true }).waitFor()
    await shot('welcome-small')
    await page.setViewportSize({ width: 680, height: 620 })
    await shot('welcome')
    await input.fill('阿拉斯塔有什么值得注意的？')
    await input.press('Enter')
    const first = page.locator('article.evidence p').first()
    await first.waitFor()
    const answer = await first.textContent()
    assert.match(answer, /黄金钟铃/)
    await page.locator('article.evidence').getByRole('button', { name: '复制消息' }).click()
    assert.equal(await page.evaluate(() => window.copied), answer)
    await shot('conversation')
    await button('新对话').click()
    await page.locator('.welcome').waitFor()
    await input.fill('换戒指要看什么？')
    await input.press('Enter')
    await page.locator('article.coach').waitFor()
    await button('聊天历史').press('Enter')
    const list = page.locator('.chat-hits button')
    await list.nth(1).waitFor()
    assert(await page.getByRole('textbox', { name: '搜索聊天' }).evaluate(el => el === document.activeElement))
    assert.equal(await list.count(), 2)
    await shot('history')
    await page.setViewportSize({ width: 440, height: 460 })
    const search = page.getByLabel('搜索聊天')
    await search.fill('没有这个字符串')
    await page.getByText('没有找到相关对话。').waitFor()
    await search.fill('黄金钟铃')
    await list.first().waitFor()
    assert.equal(await list.count(), 1)
    await shot('history-search')
    await list.first().press('Enter')
    await page.getByRole('dialog').waitFor({ state: 'hidden' })
    await first.waitFor()
    assert.equal(await first.textContent(), answer)
    assert.doesNotMatch(await page.getByRole('log').innerText(), /换戒指/)
    await button('再提示一点').click()
    await page.locator('article.evidence').nth(1).waitFor()
    assert.equal(qa.status().level, 2)
    await shot('conversation-small')
    await button('地图清单').click()
    await page.locator('.zone-detail').waitFor()
    await shot('atlas-small')
    await page.keyboard.press('Escape')
    await button('设置与工具').click()
    await shot('settings-small')
    await button('提醒依据与记录').click()
    assert.equal(await page.locator('.chat-hits').count(), 0)
    await shot('activity')
    await page.keyboard.press('Escape')
    await page.close()
    assert.deepEqual(qa.errors, [])
    assert.equal(calls.length, 0)
    console.log('PASS local history search, copy stub, keyboard resume, trace separation and 440/680 layouts')

    dispatch('reset')
    qa.deepseek('enable_context', key())
    const a = qa.status().chat.active
    const firstQuestion = '合成问题甲'
    assert.deepEqual(await ask(firstQuestion), [firstQuestion])
    dispatch('note', '本地私人约定')
    const b = next()
    assert.deepEqual(await ask('合成问题乙'), ['合成问题乙'])
    const stale = qa.status().chat.revision
    open(a)
    op({ op:'say', text:'过期的排队输入' }, stale)
    assert.deepEqual(await ask('甲的追问'), [firstQuestion, '模拟回答1', '甲的追问'])
    assert.equal(qa.status().note, '本地私人约定')
    assert.equal(find('本地私人约定').length, 1)
    assert.equal(find('过期的排队输入').length, 0)
    open(b)
    assert.deepEqual(await ask('乙的追问'), ['合成问题乙', '模拟回答2', '乙的追问'])
    dispatch('clear_context')
    open(a)
    assert.deepEqual(await ask('清空后'), ['清空后'])
    qa.deepseek('enable')
    open(b)
    assert.deepEqual(await ask('单轮乙'), ['单轮乙'])
    qa.deepseek('enable_context', key())
    open(a)
    assert.deepEqual(await ask('换密钥后'), ['换密钥后'])
    stall = true
    op({ op:'say', text:'不应完成的请求' })
    await until(() => calls.length === 8 && qa.status().thinking)
    find('甲')
    assert(qa.status().thinking)
    open(b)
    assert(!qa.status().thinking)
    stall = false
    assert.deepEqual(await ask('中止后'), ['中止后'])
    console.log('PASS consented A/B/A, stale request, local-only notes, clear, key rotation, search and cancellation')

    dispatch('model', 'test-chat')
    assert.deepEqual(await ask('本机甲'), ['本机甲'])
    const n = calls.length
    open(a)
    assert.deepEqual(await ask('本机乙'), ['本机乙'])
    open(b)
    assert.deepEqual(await ask('本机甲继续'), ['本机甲', '模拟回答' + n, '本机甲继续'])
    dispatch('model', 'test-other')
    open(a)
    assert.deepEqual(await ask('切本机模型后'), ['切本机模型后'])
    const old = qa.status().chat.revision
    dispatch('profile', '2')
    assert.equal(find('').length, 0)
    op({ op: 'say', text: '旧角色未送达' }, old)
    assert(qa.status().chat.empty)
    assert.equal(qa.status().note, '')
    dispatch('note', '只在本局')
    dispatch('reset')
    assert.equal(find('').length, 0)
    console.log('PASS Ollama A/B/A, model replacement, other profile and new session')
  } finally { await qa.close() }
}

run().catch(e => { console.error(e); process.exitCode = 1 }).finally(() => {
  server.closeAllConnections()
  server.close()
})
