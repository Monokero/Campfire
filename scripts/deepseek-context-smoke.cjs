// node scripts/deepseek-context-smoke.cjs target/release
// Real Rust daemon, synthetic log and credentials, loopback provider only.
const { createSession, delay } = require('./headless-workbench.cjs')
const { randomUUID } = require('node:crypto')
const assert = require('node:assert/strict')
const http = require('node:http')
const fs = require('node:fs')
const path = require('node:path')

const calls = []
let hold = false
let pending
const server = http.createServer(async (req, res) => {
  const bytes = []
  for await (const chunk of req) bytes.push(chunk)
  assert.equal(req.url, '/chat/completions')
  calls.push(JSON.parse(Buffer.concat(bytes)).messages)
  if (hold) { pending = res; return }
  res.end(JSON.stringify({
    choices: [{ message: { content: '测试回复' + calls.length }, finish_reason: 'stop' }],
    usage: { prompt_tokens: 8, completion_tokens: 5, total_tokens: 13 },
  }))
})
async function wait(predicate, ms = 6000) {
  const start = Date.now()
  while (!predicate()) {
    if (Date.now() - start > ms) throw Error('simulation timed out')
    await delay(160)
  }
}
async function test() {
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
  const qa = createSession(process.argv[2], server.address().port)
  const send = (type, value) => qa.dispatch({ type, value })
  const status = () => qa.status().deepseek
  const key = () => 'sk-test-' + randomUUID()
  async function ask(question) {
    const n = calls.length
    send('say', question)
    await wait(() => calls.length > n && !qa.status().thinking)
    assert.equal(calls.length, n + 1)
    const messages = calls.at(-1)
    assert.deepEqual(messages.at(-1), { role: 'user', content: question })
    assert.equal(messages.filter(m => m.content === question).length, 1)
    assert.doesNotMatch(JSON.stringify(messages), /私密|旧单轮|回城提醒我|已取消|我在哪/)
    return messages
  }
  async function zone(id, name) {
    qa.area(id, name, 34)
    await wait(() => qa.status().campaign.area === name)
  }
  async function alert(id, field, townId, town) {
    const count = calls.length
    await zone(id, field)
    await zone(townId, town)
    await wait(() => qa.status().history.some(row => row.kind === 'alert'), 14000)
    assert.equal(calls.length, count)
    return qa.status().history.findLast(row => row.kind === 'alert').text
  }
  try {
    await qa.start()
    qa.deepseek('enable', key())
    assert.equal(status().context, false)
    send('say', '旧单轮内容')
    await wait(() => calls.length && !qa.status().thinking)
    assert.equal(calls[0].length, 2)
    const question = await alert('G3_4', '蛇毒地窟', 'G3_town', '金字塔营地')
    assert.match(question, /最近更怕被晕/)
    qa.deepseek('enable_context')
    assert.equal(status().contextHint, '蛇毒地窟 · 蠕动与逝去')
    const first = await ask('近战最怕被晕，我倾向选提高眩晕阈值的。')
    assert.deepEqual(first.map(m => m.role), ['system', 'assistant', 'user'])
    assert.equal(first[1].content, question)
    assert.match(first[0].content, /城镇「金字塔营地」/)
    assert.match(first[0].content, /蛇毒地窟.*蠕动与逝去.*晕眩阈值提高25%.*元素异常状态阈值提高30%.*魔力再生率提高25%/)
    assert(!qa.status().campaign.marks.venom)
    const second = await ask('另外几种选择差在哪里？')
    assert.deepEqual(second.map(m => m.role), ['system', 'assistant', 'user', 'assistant', 'user'])
    assert.match(second[0].content, /三选一/)
    assert.equal(second[1].content, question)
    assert.equal(second[2].content, first[2].content)
    assert.equal(second[3].content, '测试回复2')
    console.log('PASS real return-to-town question, opt-in, distinct town/quest, second follow-up and no marking')
    await zone('G1_11', '猎场')
    const moved = await ask('还能再解释一下吗？')
    assert.match(moved[0].content, /当前地图是猎场/)
    assert.match(moved[0].content, /历史第1轮提问时在「金字塔营地」/)
    assert.equal(status().contextTurns, 3)
    const changed = await ask('换个话题，防御该怎么搭？')
    assert.equal(changed.length, 2)
    assert(!JSON.stringify(changed).includes('蛇毒地窟'))
    send('reset')
    const crow = await alert('G1_11', '猎场', 'G1_town', '克里费尔营地')
    const book = await ask('书已经捡了，还没使用')
    assert.equal(book[1].content, crow)
    assert.match(book[0].content, /猎场.*悬铃巨鸦.*武器组天赋点/)
    assert(!JSON.stringify(book).includes('蛇毒地窟'))
    console.log('PASS same-player travel, topic change and second atlas reward')
    send('clear_context')
    send('note', '私密便笺')
    send('say', '回城提醒我私密约定')
    send('say', '我在哪')
    send('clue', 'venom')
    const reminder = await ask('应该怎么选呢')
    assert.deepEqual(reminder.map(m => m.role), ['system', 'assistant', 'user'])
    assert.match(reminder[1].content, /最近更怕被晕/)
    send('clear_context')
    assert.equal(status().contextTurns, 0)
    assert.equal(status().contextHint, '')
    assert.equal((await ask('先讨论戒指')).length, 2)
    hold = true
    send('say', '已取消的内容')
    await wait(() => pending)
    send('clear_context')
    await wait(() => pending.destroyed)
    hold = false
    assert.equal((await ask('重新聊护甲')).length, 2)
    console.log('PASS private notes and local reports omitted, clear cancels pending request and prevents replay')
    await qa.close()
    await qa.start()
    assert(status().context && !status().enabled && !status().contextTurns)
    qa.deepseek('enable_auto_context')
    await qa.close()
    await qa.start()
    assert(status().context && status().enabled && !status().contextTurns)
    assert.equal((await ask('重启后的提问')).length, 2)
    qa.deepseek('enable', key())
    assert(!status().context && !status().contextTurns)
    qa.deepseek('enable_context')
    qa.deepseek('delete')
    assert(!status().context && !status().saved)
    for (const name of fs.readdirSync(qa.dir).filter(n => /^(model-|deepseek-)/.test(n))) {
      const body = fs.readFileSync(path.join(qa.dir, name)).toString()
      assert.doesNotMatch(body, /私密|最近更怕|近战最怕|测试回复|蛇毒|sk-test-/)
    }
    console.log('PASS preference independent of startup, no saved dialogue, replacement and deletion')
  } finally {
    await qa.close()
  }
}
test().catch(e => { console.error(e); process.exitCode = 1 }).finally(() => {
  server.closeAllConnections()
  server.close()
})
