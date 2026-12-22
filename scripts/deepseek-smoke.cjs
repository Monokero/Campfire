// node scripts/deepseek-smoke.cjs target/release
// Runs only against a synthetic loopback server, a private data directory and a headless browser.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const http = require('node:http')
const { randomUUID } = require('node:crypto')
const { createSession, delay } = require('./headless-workbench.cjs')

const requests = []
let code = 200
const mock = http.createServer(async (req, res) => {
  const chunks = []
  for await (const chunk of req) chunks.push(chunk)
  const body = Buffer.concat(chunks).toString()
  requests.push({ method: req.method, url: req.url, auth: req.headers.authorization, body, res })
  if (code === 'wait') return
  if (code !== 200) {
    res.writeHead(code, { Location: '/must-not-follow' })
    res.end(req.headers.authorization)
    return
  }
  res.setHeader('Content-Type', 'application/json')
  if (req.url === '/models') res.end(JSON.stringify({ data: [{ id: 'deepseek-flash' }] }))
  else res.end(JSON.stringify({
    choices: [{ message: { content: '合成回复' }, finish_reason: 'stop' }],
    usage: { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 },
  }))
})

async function wait(fn) {
  for (let i = 0; i < 60; i++) {
    await delay(90)
    if (fn()) return
  }
  throw new Error('condition not met')
}

async function run() {
  await new Promise(resolve => mock.listen(0, '127.0.0.1', resolve))
  const qa = createSession(process.argv[2], mock.address().port)
  const file = path.join(qa.dir, 'deepseek.dpapi')
  const key = 'sk-test-' + randomUUID()
  const other = 'sk-test-' + randomUUID()
  const noKeys = (value) => assert(!value.includes(key) && !value.includes(other))
  const say = (value) => qa.dispatch({ type: 'say', value })
  const status = () => qa.status().deepseek
  try {
    await qa.start()
    assert(!status().enabled && !status().saved)
    qa.area('G1_1', '污流河畔')
    await wait(() => qa.status().sensing.area === '污流河畔')
    say('本地私密内容')
    const page = await qa.open({ width: 1050, height: 690 })
    const button = (name) => page.getByRole('button', { name, exact: true })
    const settings = () => button('模型设置').click()
    const input = page.getByLabel('DeepSeek API Key')
    const dialog = page.getByRole('dialog')
    await settings()
    await button('DeepSeek').click()
    assert.match(await dialog.innerText(), /按量计费/)
    assert.equal(await input.getAttribute('type'), 'password')
    await input.fill(key)
    await button('测试连接').click()
    await dialog.getByText(/连接成功/).waitFor()
    assert.equal(requests.length, 1)
    assert.equal(requests[0].method, 'GET')
    assert.equal(requests[0].url, '/models')
    assert.equal(requests[0].body, '')
    assert(requests[0].auth === 'Bearer ' + key)
    assert(!status().enabled && !status().saved && !fs.existsSync(file))
    await button('保存并启用').click()
    await dialog.waitFor({ state: 'hidden' })
    assert(status().saved && status().enabled)
    const cipher = fs.readFileSync(file)
    noKeys(cipher)
    noKeys(JSON.stringify(qa.status()))
    console.log('PASS masked key, GET-only test, explicit activation and encrypted file')
    const chat = page.getByRole('textbox', { name: '和篝火说话' })
    await chat.fill(key)
    await page.getByText(/已拦截疑似密钥/).waitFor()
    assert.equal(await chat.inputValue(), '')
    say('我在哪')
    assert.equal(requests.length, 1)
    const query = '防御怎么选？"测试" 路径\\abc\n请简洁。'
    await chat.fill(query)
    await button('发送').click()
    await page.getByText('合成回复').waitFor()
    assert.equal(requests.length, 2)
    const post = requests[1]
    assert.equal(post.method, 'POST')
    assert.equal(post.url, '/chat/completions')
    assert(post.auth === 'Bearer ' + key)
    noKeys(post.body)
    const msg = JSON.parse(post.body)
    assert.equal(msg.model, 'deepseek-flash')
    assert.equal(msg.messages.length, 2)
    assert.equal(msg.messages[1].content, query)
    assert.match(msg.messages[0].content, /污流河畔/)
    assert.doesNotMatch(post.body, /本地私密内容|我在哪/)
    console.log('PASS accidental paste blocked, local commands, single-turn request and response')
    await settings()
    assert.equal(await input.inputValue(), '')
    await input.fill(other)
    assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth + 1))
    await button('替换并启用').click()
    await dialog.waitFor({ state: 'hidden' })
    assert(!fs.readFileSync(file).equals(cipher))
    code = 302
    qa.deepseek('test')
    await wait(() => status().status === 'blocked')
    assert(requests.at(-1).auth === 'Bearer ' + other)
    assert(!requests.some(req => req.url === '/must-not-follow'))
    code = 401
    say('法术和攻击的区别')
    await wait(() => !status().enabled && status().status === 'invalid')
    noKeys(JSON.stringify(qa.status()))
    assert(qa.status().history.some(item => item.text.includes('已切回本地引导')))
    console.log('PASS key rotation, no redirects, safe authentication failure')
    qa.deepseek('enable')
    code = 'wait'
    say('给个例子')
    await wait(() => requests.length === 5)
    assert(qa.status().thinking)
    await settings()
    await button('删除密钥').click()
    await button('确认删除').click()
    await wait(() => requests.at(-1).res.destroyed)
    assert(!fs.existsSync(file) && !status().saved && !status().enabled && !qa.status().thinking)
    noKeys(JSON.stringify(qa.status()))
    assert.equal(qa.errors.length, 0)
    console.log('PASS deleting key cancels pending request and removes ciphertext')
  } finally {
    await qa.close()
  }
}
run().catch(e => { console.error(e); process.exitCode = 1 }).finally(() => {
  mock.closeAllConnections()
  mock.close()
})
