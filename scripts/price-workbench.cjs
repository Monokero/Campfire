// Headless, no real clipboard, prices, market pages or game windows.
const { createSession } = require('./headless-workbench.cjs')
const assert = require('node:assert/strict')
const path = require('node:path')
const fs = require('node:fs')

const armour = [
  '物品类别: 靴子', '稀有度: 稀有', '霜影 步伐', '铁鳞长靴', '--------',
  '品质: +20%', '护甲: 115', '--------', '物品等级: 81', '--------',
  '{ 前缀属性 "试验" (等阶：2) — 速度 }', '移动速度提高 30%',
  '{ 后缀属性 "试验" (等阶：3) — 火焰 }', '火焰抗性 +37 (36-40)%',
  '{ 前缀属性 "试验" (等阶：4) — 生命 }', '+90 最大生命',
].join('\r\n')
const currency = '物品类别: 可堆叠通货\n稀有度: 通货\n神圣石\n--------\n堆叠数量: 3/10'
const session = createSession(process.argv[2])
const shots = process.argv[3] || session.dir
const snap = (page, name) => page.screenshot({path:path.join(shots, name + '.png')})
const by = (page, name) => page.getByRole('button', { name, exact:true })
async function fake(page) {
  await page.evaluate(() => {
    window.calls=[]
    window.queue=[]
    window.key='normal'
    const old=window.__TAURI_INTERNALS__.invoke
    Object.defineProperty(navigator, 'clipboard', {value:{writeText:async s=>{window.lastCopy=s}}})
    window.__TAURI_INTERNALS__.invoke = async function(command,args) {
      if (command==='price_next') return window.queue.shift() || null
      if (command==='expand_price') return
      if (command==='pin_price') return args.pinned
      if (command==='price_prefs') return window.key = args?.value || window.key
      if (command==='currency_board') {
        window.calls.push([command,args])
        if(window.offline) throw '模拟行情不可用。'
        const at=new Date(Date.now()+8*3600000).toISOString().slice(0,19).replace('T',' ')
        return {season:'演示数据',cached:false,rows:[{name:'神圣石',unit:'e',buy:44,sell:40,at}]}
      }
      if(command==='open_market' || command==='close_price'){window.calls.push([command,args]);return}
      return old(command,args)
    }
  })
}
async function inspect() {
  fs.mkdirSync(shots,{recursive:true})
  await session.start()
  const page=await session.open({width:890,height:630})
  await fake(page)
  await by(page,'快速查价').click()
  await page.getByLabel('游戏查价快捷键').selectOption('shift')
  await page.getByText('游戏中按 Ctrl+Shift+D',{exact:false}).waitFor()
  await snap(page,'workbench-price')
  await page.getByLabel('粘贴物品信息').fill(armour)
  await by(page,'识别物品').click()
  await by(page,'复制基底').click()
  assert.equal(await page.evaluate(()=>window.lastCopy),'铁鳞长靴')
  await page.locator('.price-samples summary').click()
  await page.getByLabel('挂价样本').fill('4e\n12 崇高石\n6e\n1 神圣石\ninvalid')
  await page.getByText('中位 6').waitFor()
  await page.getByText('1 行未识别',{exact:false}).waitFor()
  await by(page,'通货行情').click()
  await by(page,'物品查价').click()
  await page.getByText('中位 6').waitFor()
  const min=page.getByLabel(/速度.*最低/)
  assert.equal(await min.inputValue(),'27')
  await min.fill('23')
  assert.equal(await page.getByLabel('挂价样本').inputValue(),'')
  const max=page.getByLabel(/速度.*最高/)
  await max.fill('20')
  await page.getByRole('alert').waitFor()
  assert.equal(await by(page,'复制条件').count(),0)
  await max.fill('33')
  await by(page,'复制条件').click()
  assert.match(await page.evaluate(()=>window.lastCopy), /≥ 23 且 ≤ 33/)
  await by(page,'国服市集').click()
  assert.equal((await page.evaluate(()=>window.calls))[0][0],'open_market')
  await page.keyboard.press('Escape')
  await by(page,'快速查价').click()
  await page.getByLabel('粘贴物品信息').fill('unrelated')
  await by(page,'识别物品').click()
  await page.getByRole('alert').waitFor()
  const paste = (element, text) => element.evaluate((node, raw) => {
    const data = new DataTransfer()
    data.setData('text/plain',raw)
    node.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))
  },text)
  await paste(page.getByLabel('粘贴物品信息'), armour)
  await by(page,'复制条件').waitFor()
  await page.locator('.price-samples summary').click()
  await page.getByLabel('挂价样本').fill('8e')
  await paste(page.getByLabel('挂价样本'), currency)
  await page.getByLabel('数量').waitFor()
  await paste(page.getByLabel('数量'), armour)
  await page.locator('.price-samples summary').click()
  assert.equal(await page.getByLabel('挂价样本').inputValue(),'')
  await by(page,'关闭快速查价').click()
  await page.context().addInitScript(() => {
    let bridge={metadata:{currentWindow:{label:'price'}},invoke:async cmd=>cmd==='price_prefs'?'normal':null}
    Object.defineProperty(window,'__TAURI_INTERNALS__',{
      get(){return bridge},set(){ }
    })
  })
  await page.setViewportSize({width:432,height:605})
  await page.reload()
  await fake(page)
  const next = msg=>page.evaluate(value=>window.queue.push(value),msg)
  await next({status:'waiting'})
  await page.getByRole('status').waitFor()
  await page.setViewportSize({width:432,height:410})
  await snap(page,'price-copy')
  await page.setViewportSize({width:432,height:605})
  await next({status:'item',text:armour})
  await by(page,'复制条件').waitFor()
  await by(page,'跨窗口保留查价').click()
  await snap(page,'price-equipment')
  await page.locator('.price-samples summary').click()
  await page.getByLabel('挂价样本').fill('12e\n2d\n16e\n18e\n21e')
  await page.locator('.price-filters > button').first().click()
  await snap(page,'price-samples')
  await next({status:'waiting'})
  await page.getByRole('status').waitFor()
  assert.equal(await page.getByText('霜影 步伐').count(),0)
  await next({status:'retry'})
  await page.getByText('未能确认新的游戏物品。',{exact:false}).waitFor()
  await next({status:'item',text:currency})
  await page.getByLabel('数量').waitFor()
  assert.deepEqual(await page.evaluate(()=>window.calls),[])
  await by(page,'获取行情').click()
  await page.getByText('132',{exact:true}).waitFor()
  await snap(page,'price-currency')
  await page.getByLabel('数量').fill('5')
  await page.getByText('200',{exact:true}).waitFor()
  await page.evaluate(()=>window.offline=true)
  await by(page,'刷新行情').click()
  await page.getByRole('alert').waitFor()
  assert.equal(await page.getByText('200',{exact:true}).count(),0)
  assert((await page.evaluate(()=>window.calls)).every(([cmd,args])=>cmd==='currency_board' && !Object.keys(args ?? {}).length))
  await by(page,'关闭快速查价').click()
  assert.deepEqual(session.errors,[])
  console.log('PASS price panel, shortcut, filters, manual samples, currency, failure, repeat and close.',shots)
}
inspect().catch(e=>{console.error(e); process.exitCode=1}).finally(()=>session.close())
