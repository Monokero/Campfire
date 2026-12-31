// node scripts/model-settings-smoke.cjs target/release
// Real release daemon, synthetic local counters and a headless copy of the built UI.
// No inference, model-list queries or external connections.
const { createSession } = require('./headless-workbench.cjs')
const assert = require('node:assert/strict')
const { randomUUID } = require('node:crypto')
const fs = require('node:fs')
const path = require('node:path')

const qa = createSession(process.argv[2], 9)
function day(offset, success, failed, input, output) {
  const now = new Date()
  now.setDate(now.getDate() - offset)
  const date = [now.getFullYear(), now.getMonth() + 1, now.getDate()]
    .map(n => String(n).padStart(2, '0')).join('-')
  return { date, success, failed, incomplete: 0, unknown: 0, missing: failed, input, output, total: input + output }
}
function total(...args) {
  const { date, ...sum } = day(0, ...args)
  return sum
}

async function run() {
  const fixture = {
    deepseek: { total: total(40, 2, 900, 250), days: [day(0, 2, 0, 60, 20), day(2, 0, 1, 0, 0)] },
    ollama: { total: total(4, 0, 161, 28), days: [day(0, 1, 0, 15, 10)] },
  }
  fs.writeFileSync(path.join(qa.dir, 'model-usage-v1.json'), JSON.stringify(fixture))
  await qa.start()
  const page = await qa.open({ width: 890, height: 630 })
  const mode = () => qa.status().modelSettings.startup
  const click = (name, root = page) => root.getByRole('button', { name, exact: true }).click()
  const settings = page.getByRole('dialog', { name: '模型设置' })
  const usage = page.getByRole('dialog', { name: '模型用量' })
  const check = page.getByRole('checkbox', { name: '随篝火启动自动启用' })
  const startup = settings.locator('label').filter({ has: check })
  const key = page.getByLabel('DeepSeek API Key')
  const fits = async dialog =>
    assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth + 1 && el.scrollHeight <= el.clientHeight + 1))

  await click('模型设置')
  await click('DeepSeek')
  assert(!await check.isChecked())
  await key.fill('sk-test-' + randomUUID())
  await check.check()
  assert.equal(mode(), 'off')
  await click('保存并启用')
  await settings.waitFor({ state: 'hidden' })
  assert.equal(mode(), 'deepseek')
  await click('DeepSeek · 单轮')
  assert(await check.isChecked())
  await fits(settings)
  await click('模型用量')
  await fits(usage)
  await usage.getByText(/自由问答与顾问分析.*图文顾问 → 查攻略/).waitFor()
  const rows = usage.locator('tbody tr')
  const cells = i => rows.nth(i).locator('td').allTextContents()
  assert.equal(await rows.count(), 8)
  assert.deepEqual(await cells(0), ['46', '2', '2', '1,061', '278', '1,339'])
  assert.deepEqual(await cells(1), ['3', '0', '0', '75', '30', '105'])
  assert.deepEqual(await cells(2), ['0', '—', '—', '—', '—', '—'])
  assert.deepEqual(await cells(3), ['1', '1', '1', '—', '—', '—'])
  await click('Ollama', usage)
  assert.equal((await cells(0)).at(-1), '189')
  await click('DeepSeek', usage)
  assert.equal((await cells(0)).at(-1), '1,150')
  await page.keyboard.press('Escape')
  await usage.waitFor({ state: 'hidden' })
  console.log('PASS totals, 7 local dates, provider filters, missing/failed/empty, dialog size and Esc')
  await check.uncheck()
  await click('保存设置')
  await startup.getByText('已关闭', { exact: true }).waitFor()
  assert.equal(mode(), 'off')
  assert(qa.status().deepseek.enabled)
  await check.check()
  await click('保存设置')
  await startup.getByText('已保存', { exact: true }).waitFor()
  await key.fill('sk-test-' + randomUUID())
  assert(!await check.isChecked())
  await click('替换并启用')
  await settings.waitFor({ state: 'hidden' })
  assert.equal(mode(), 'off')
  await click('DeepSeek · 单轮')
  await click('Ollama')
  await page.getByLabel('本地模型名').fill('test-small')
  await check.check()
  await click('使用模型')
  await settings.waitFor({ state: 'hidden' })
  assert.equal(mode(), 'ollama')
  assert(!qa.status().deepseek.enabled)
  assert.deepEqual(qa.errors, [])
  console.log('PASS opt-in, current session after opt-out, key replacement and switching to Ollama')
}
run().catch(error => { console.error(error); process.exitCode = 1 }).finally(qa.close)
