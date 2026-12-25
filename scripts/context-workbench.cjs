// node scripts/context-workbench.cjs target/release [screenshot-directory]
// Real daemon + headless React, user-free test log, fake key and loopback-only model.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const http = require('node:http')
const path = require('node:path')
const { randomUUID } = require('node:crypto')
const { createSession, delay } = require('./headless-workbench.cjs')

const calls = []
const prompt = '刚才经过「蛇毒地窟」。最近更怕被晕、吃异常，还是缺蓝？'
const response = '我打近战，最怕被晕，想选第一项'
const answers = ['可以，我们聊聊。', '那就选提高 25% 晕眩阈值的饮剂。回营地找塞尔维，领到后记得使用。', '先搜地窟深处倒下的人，拿到骸蛇毒液后回营地。', '好，聊聊别的。']
const mock = http.createServer(async (req, res) => {
  const chunks = []
  for await (const chunk of req) chunks.push(chunk)
  assert.equal(req.url, '/chat/completions')
  calls.push(JSON.parse(Buffer.concat(chunks).toString()).messages)
  if (calls.length > answers.length) return // leave a request in flight
  res.setHeader('content-type', 'application/json')
  res.end(JSON.stringify({
    choices: [{ message: { content: answers[calls.length - 1] }, finish_reason: 'stop' }],
    usage: { prompt_tokens: 10, completion_tokens: 5, total_tokens: 15 },
  }))
})

async function run() {
  await new Promise(resolve => mock.listen(0, '127.0.0.1', resolve))
  const qa = createSession(process.argv[2], mock.address().port)
  const screen = process.argv[3]
  if (screen) fs.mkdirSync(screen, { recursive: true })
  try {
    await qa.start()
    const fakeKey = () => 'sk-test-' + randomUUID()
    assert.equal(qa.deepseek('enable_auto', fakeKey()).deepseek.context, false)
    const page = await qa.open({ width: 890, height: 630 })
    const button = name => page.getByRole('button', { name, exact: true })
    const single = button('DeepSeek · 单轮')
    const multi = button('DeepSeek · 连续')
    const clear = button('清空上下文')
    const context = page.getByRole('checkbox', { name: '连续对话' })
    const startup = page.getByRole('checkbox', { name: '随篝火启动自动启用' })
    const key = page.getByLabel('DeepSeek API Key')
    const input = page.getByLabel('和篝火说话')
    const dialog = page.getByRole('dialog', { name: '模型设置' })
    const capture = async (name) => {
      if (!screen) return
      if (await key.isVisible()) assert.equal(await key.inputValue(), '')
      await page.mouse.move(2, 2)
      await page.screenshot({ path: path.join(screen, name + '.png') })
    }
    const send = async (message, i) => {
      await input.fill(message)
      await input.press('Enter')
      await page.getByText(answers[i], { exact: true }).waitFor()
      assert.equal(calls.length, i + 1)
    }
    await single.waitFor()
    await send('可以聊聊吗？', 0)
    qa.area('G3_4', '蛇毒地窟', 38)
    await page.getByRole('heading', { name: '蛇毒地窟' }).waitFor()
    qa.area('G3_town', '金字塔营地', 40)
    await page.getByText(prompt, { exact: true }).waitFor({ timeout: 14000 })
    await capture('context-single')
    await input.fill(response)
    await single.press('Enter')
    assert(!await context.isChecked() && await startup.isChecked())
    assert.equal(await key.inputValue(), '')
    await context.press('Space')
    assert(await context.isChecked())
    assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight))
    await capture('context-settings')
    await page.keyboard.press('Escape')
    assert(!qa.status().deepseek.context)
    await button('模型设置').click()
    assert(!await context.isChecked())
    await context.check()
    await button('保存设置').click()
    await multi.waitFor()
    await clear.waitFor()
    assert.equal(qa.status().modelSettings.startup, 'deepseek')
    assert.equal(await input.inputValue(), response)
    assert.equal(calls.length, 1)
    console.log('PASS single-turn default, click and keyboard, no implicit request, draft and startup kept')

    await send(response, 1)
    assert.deepEqual(calls[1].slice(1), [{ role: 'assistant', content: prompt }, { role: 'user', content: response }])
    assert.match(calls[1][0].content, /25%/)
    assert.doesNotMatch(JSON.stringify(calls[1]), /可以聊聊吗/)
    assert.match(await input.getAttribute('placeholder'), /蛇毒地窟.+1 轮/)
    await page.setViewportSize({ width: 1200, height: 800 })
    await capture('context-chat')
    await send('在哪里拿？', 2)
    assert.equal(calls[2].at(-2).content, answers[1])
    await clear.click()
    await clear.waitFor({ state: 'hidden' })
    assert(await multi.isVisible() && await page.getByText(prompt).isVisible())
    await send('聊点别的吧', 3)
    assert.equal(calls[3].length, 2)
    assert.doesNotMatch(JSON.stringify(calls[3]), /蛇毒地窟|近战/)
    await input.fill('再讲一个例子')
    await input.press('Enter')
    await page.getByText('DeepSeek 正在回答…').waitFor()
    await clear.press('Enter')
    await clear.waitFor({ state: 'hidden' })
    assert(!qa.status().thinking && qa.status().deepseek.context)
    console.log('PASS pending map reminder, reply and follow-up, clear without erasing UI, cancellation')

    await multi.click()
    await key.fill(fakeKey())
    assert(!await startup.isChecked() && !await context.isChecked())
    await key.fill('')
    assert(await startup.isChecked() && await context.isChecked())
    await startup.uncheck()
    await button('保存设置').click()
    await button('已启用').waitFor()
    assert.equal(qa.status().modelSettings.startup, 'off')
    assert(qa.status().deepseek.context)
    await button('本地引导').click()
    await button('切回本地引导').click()
    await button('模型设置').click()
    await button('DeepSeek').click()
    assert(await context.isChecked() && !await startup.isChecked())
    await button('启用').click()
    await multi.click()
    await context.uncheck()
    await button('保存设置').click()
    await single.waitFor()
    assert(!qa.status().deepseek.context)
    assert.deepEqual(qa.errors, [])
    console.log('PASS independent startup and same-key consent, replacement opt-out, single-turn reset')
  } finally {
    await qa.close()
  }
}
run().catch(error => { console.error(error); process.exitCode = 1 }).finally(() => {
  mock.closeAllConnections()
  mock.close()
})
