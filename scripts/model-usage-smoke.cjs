// node scripts/model-usage-smoke.cjs target/release
// Real daemon + isolated DPAPI files + loopback-only providers, no account or user data.
const { createSession, delay } = require('./headless-workbench.cjs')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const { randomUUID } = require('node:crypto')
const http = require('node:http')

const counts = []
let ollamaMessages
let code = 200
let response
const server = http.createServer(async (request, reply) => {
  const chunks = []
  for await (const chunk of request) chunks.push(chunk)
  const route = request.url
  if (route === '/api/chat') ollamaMessages = JSON.parse(Buffer.concat(chunks)).messages
  counts.push(route)
  assert(['/chat/completions', '/models', '/api/chat'].includes(route))
  reply.writeHead(code, { 'content-type': 'application/json' })
  reply.end(JSON.stringify(route === '/models' ? { data: [{ id: 'deepseek-flash' }] } : response))
})
const key = 'sk-test-' + randomUUID()
const mock = (usage, reason = 'stop', content = '合成测试回答') => ({
  choices: [{ message: { content }, finish_reason: reason }], usage,
})
const tokens = {
  prompt_tokens: 7, completion_tokens: 5, total_tokens: 12,
  prompt_cache_hit_tokens: 4, prompt_cache_miss_tokens: 3,
  completion_tokens_details: { reasoning_tokens: 3, safety_tokens: 1 },
}
async function run() {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  const port = server.address().port
  process.env.CAMPFIRE_OLLAMA_TEST_PORT = String(port)
  const qa = createSession(process.argv[2], port)
  const cmd = (type, value) => qa.dispatch({ type, value })
  const mode = () => qa.status().modelSettings.startup
  const restart = async () => {
    const before = counts.length
    await qa.close()
    await qa.start()
    await delay(180)
    assert.equal(counts.length, before)
  }
  const complete = async () => {
    for (let n = 0; n < 40; ++n) {
      await delay(95)
      const s = qa.status()
      if (!s.thinking && s.deepseek.status !== 'testing') return s
    }
    throw new Error('No response from isolated daemon')
  }
  const ask = async (json, httpCode = 200, question = '合成问题：词缀怎么选') => {
    code = httpCode
    response = json
    cmd('say', question)
    const result = await complete()
    code = 200
    return result.usage
  }
  const usageFile = path.join(qa.dir, 'model-usage-v1.json')
  const prefFile = path.join(qa.dir, 'model-startup-v1.json')
  try {
    await qa.start()
    assert.equal(mode(), 'off')
    assert.equal(qa.status().usage.deepseek.days.length, 7)
    qa.deepseek('test', key)
    assert.equal((await complete()).deepseek.status, 'ok')
    qa.deepseek('enable', key)
    await restart()
    assert(!qa.status().deepseek.enabled)
    qa.deepseek('enable_auto')
    await restart()
    assert.equal(mode(), 'deepseek')
    assert(qa.status().deepseek.enabled)
    cmd('say', '我在哪')
    assert.equal(counts.length, 1)
    assert.equal(qa.status().usage.deepseek.total.success, 0)
    console.log('PASS opt-in only, reboot, startup offline and no local or model-list usage counted')
    await ask(mock(tokens))
    await ask(mock(undefined))
    await ask(mock({ ...tokens, total_tokens: 999 }))
    await ask(mock(tokens, 'length'))
    const summary = (await ask(mock(tokens, 'stop', ''))).deepseek
    assert.deepEqual(summary.total, {
      success: 3, unknown: 2, failed: 2, incomplete: 2, missing: 2, input: 21, output: 15, total: 36,
    })
    const { date, ...today } = summary.days[0]
    const d = new Date()
    assert.equal(date, [d.getFullYear(), String(d.getMonth() + 1).padStart(2, '0'), String(d.getDate()).padStart(2, '0')].join('-'))
    assert.deepEqual(today, summary.total)
    assert.equal(mode(), 'off')
    console.log('PASS single-counted tokens, unknown usage, mismatch, length cap and empty response')
    qa.deepseek('enable_auto')
    const tally = (await ask({ error: { message: 'synthetic' } }, 401)).deepseek.total
    assert.equal(tally.failed, 3)
    assert.equal(tally.missing, 3)
    await restart()
    assert(!qa.status().deepseek.enabled)
    assert.deepEqual(qa.status().usage.deepseek.total, tally)
    qa.deepseek('enable')
    cmd('model_startup', 'deepseek')
    cmd('model_startup', 'off')
    assert(qa.status().deepseek.enabled)
    await restart()
    assert(!qa.status().deepseek.enabled)
    console.log('PASS authentication failure disables startup, aggregate survives restart, manual opt-out')
    qa.deepseek('enable_auto')
    cmd('model_auto', 'test-local')
    await restart()
    assert.equal(mode(), 'ollama')
    assert.equal(qa.status().model, 'test-local')
    assert(!qa.status().deepseek.enabled)
    cmd('note', '私密工作台约定')
    cmd('say', '回城提醒我私密聊天约定')
    cmd('say', '我在哪')
    const localMock = { message: { content: '合成本地回答' }, done: true, done_reason: 'stop', prompt_eval_count: 8, eval_count: 19 }
    const local = await ask(localMock, 200, '本地自由问题一')
    assert.deepEqual(ollamaMessages.slice(1).map(m => m.content), ['本地自由问题一'])
    assert(!JSON.stringify(ollamaMessages).includes('私密'))
    assert.equal(counts.at(-1), '/api/chat')
    assert.equal(local.ollama.total.total, 27)
    assert.deepEqual(local.deepseek.total, tally)
    assert(!local.saveError)
    cmd('say', '回城记得清理私密物品')
    await ask(localMock, 200, '本地自由问题二')
    assert.deepEqual(ollamaMessages.slice(1).map(m => m.content), ['本地自由问题一', '合成本地回答', '本地自由问题二'])
    cmd('model', 'test-alternate')
    await ask(localMock, 200, '新模型问题')
    assert.deepEqual(ollamaMessages.slice(1).map(m => m.content), ['新模型问题'])
    cmd('reset')
    await ask(localMock, 200, '新一局问题')
    assert.deepEqual(ollamaMessages.slice(1).map(m => m.content), ['新一局问题'])
    console.log('PASS only Ollama free questions and answers, no reminders, reset and switch discard history')
    cmd('model', '')
    await restart()
    assert.equal(mode(), 'off')
    assert.equal(qa.status().model, '')
    const raw = fs.readFileSync(usageFile, 'utf8')
    assert(!raw.includes(key) && !/合成|test-local|sk-/.test(raw))
    console.log('PASS provider exclusivity, separate Ollama counters, no history or secrets in usage')
    qa.deepseek('enable_auto')
    assert(!fs.readFileSync(prefFile, 'utf8').includes(key))
    await qa.close()
    fs.writeFileSync(path.join(qa.dir, 'deepseek.dpapi'), 'damaged')
    await qa.start()
    assert(!qa.status().deepseek.enabled)
    assert.equal(mode(), 'off')
    qa.deepseek('enable_auto', key)
    qa.deepseek('delete')
    await restart()
    assert(!qa.status().deepseek.enabled && !qa.status().deepseek.saved)
    assert.equal(mode(), 'off')
    assert.deepEqual(qa.status().usage.deepseek.total, tally)
    console.log('PASS unreadable/deleted credentials prevent auto-start without resetting totals')
  } finally {
    await qa.close()
  }
}
run().catch(e => { console.error(e); process.exitCode = 1 }).finally(() => {
  server.closeAllConnections()
  server.close()
})
