// npm run build && cargo build -p campfire-core && node scripts/voice-smoke.cjs target/debug
// Real isolated core first. Simulate recognized drafts in React for the UI-only steps.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { createSession } = require('./headless-workbench.cjs')
const session = createSession(process.argv[2] || 'target/debug')

function request(scope,voice) {
  const endpoint = JSON.parse(fs.readFileSync(path.join(session.dir, 'endpoint.json')))
  return new Promise((resolve,reject) => {
    const socket = net.createConnection({ host:'127.0.0.1', port:endpoint.port }, () => {
      socket.write(JSON.stringify({token:endpoint.token,scope,voice})+'\n')
    })
    socket.setEncoding('utf8')
    socket.setTimeout(3000,()=>socket.destroy(new Error('no response')))
    let data=''
    socket.on('data',chunk=>{data+=chunk})
    socket.on('error',reject)
    socket.on('end',()=>resolve(JSON.parse(data)))
  })
}

async function run(){
  await session.start()
  const initial=session.status()
  const scope=[initial.session,initial.campaign.profile,initial.campaign.revision,initial.chat.revision].join(':')
  assert.equal((await request(scope,{type:'status'})).phase,'off')
  // No real model installation, microphone or audio playback in an isolated process.
  for(const op of [{type:'start',wake:'campfire',commands:true},{type:'install'}]){
    const result=await request(scope,op)
    assert.equal(result.enabled,false)
    assert.match(result.hint,/隔离/)
  }
  assert.equal((await request('',{type:'stop'})).phase,'off')
  assert.equal((await request('stale',{type:'review'})).phase,'error')
  const page = await session.open({width:1050,height:780})
  await page.evaluate(()=>{
    const old = window.__TAURI_INTERNALS__.invoke
    window.mockVoice={phase:'off',enabled:false,installed:false,wake:'campfire',commands:false,id:0,hint:'语音输入已关闭。'}
    window.__TAURI_INTERNALS__.invoke=async (cmd,args)=>{
      if(cmd!=='voice_control') return old(cmd,args)
      const s=window.mockVoice, c=args.control
      if(c.type==='start') Object.assign(s,{enabled:true,phase:'paused',hint:'等待游戏回到前台，当前未收音。',wake:c.wake,commands:c.commands})
      if(c.type==='discard') Object.assign(s,{id:0,draft:undefined,phase:'paused'})
      if(c.type==='stop') Object.assign(s,{id:0,draft:undefined,phase:'off',enabled:false,commands:false})
      if(c.type==='install') Object.assign(s,{phase:'installing',hint:'模拟安装，无网络访问'})
      return {...s}
    }
  })
  const button=name=>page.getByRole('button',{name,exact:true})
  // Test the embedded workbench, not only the panel in isolation. A circular
  // chat send button must never constrain the modal's text or focus ring.
  async function readable(name) {
    const el=button(name)
    await el.waitFor()
    await el.evaluate(b=>Promise.all(b.getAnimations().map(a=>a.finished)))
    const bounds=await el.evaluate(b=>{
      const rect=b.getBoundingClientRect(), range=document.createRange()
      range.selectNodeContents(b)
      const content=range.getBoundingClientRect()
      return { text:b.textContent, expanded:b.scrollWidth<=b.clientWidth+1,
        visible:rect.top>=0 && rect.bottom<=innerHeight && rect.left>=0 && rect.right<=innerWidth,
        contained:content.left>=rect.left+3 && content.right<=rect.right-3 &&
          content.top>=rect.top+1 && content.bottom<=rect.bottom-1,
        circle:rect.width<=rect.height+1, isolated:!b.closest('.composer') }
    })
    assert(bounds.expanded && bounds.visible && bounds.contained && !bounds.circle && bounds.isolated, JSON.stringify(bounds))
  }
  async function inspectFocus(name) {
    const el=button(name)
    await el.hover()
    await readable(name)
    await page.mouse.move(1,1)
    await el.focus()
    await page.keyboard.press('Shift+Tab')
    await page.keyboard.press('Tab')
    assert(await el.evaluate(b=>b.matches(':focus-visible') && parseFloat(getComputedStyle(b).outlineWidth)>=2),name)
    await readable(name)
  }
  await button('语音输入').click()
  await button('下载并校验 · 181 MB').waitFor()
  assert.equal(await button('开启语音输入').count(),0)
  await readable('下载并校验 · 181 MB')
  await page.screenshot({path:'.tools/voice-empty.png'})
  await page.setViewportSize({width:440,height:460})
  await readable('下载并校验 · 181 MB')
  await page.screenshot({path:'.tools/voice-start.png'})
  await inspectFocus('下载并校验 · 181 MB')
  await page.screenshot({path:'.tools/voice-small.png'})
  await page.getByText('离线安装',{exact:true}).click()
  assert((await page.getByRole('dialog').innerText()).includes('%LOCALAPPDATA%\\Campfire\\v1\\voice-pack'))
  await button('下载并校验 · 181 MB').click()
  await button('安装中…').waitFor()
  await page.evaluate(()=>Object.assign(window.mockVoice,{installed:true,phase:'off'}))
  await button('开启语音输入').waitFor()
  assert.equal(await page.evaluate(()=>window.mockVoice.enabled),false)
  await inspectFocus('开启语音输入')
  await page.screenshot({path:'.tools/voice-installed.png'})
  await button('你好小松').click()
  const opt=page.getByRole('checkbox',{name:'允许直接贴屏和查看装备'})
  assert.equal(await opt.isChecked(),false)
  await opt.check()
  await button('开启语音输入').click()
  await button('停止收音').waitFor()
  await page.getByText('已暂停',{exact:true}).waitFor()
  await page.locator('dialog summary').first().click()
  await page.locator('.voice-controls button:enabled').waitFor()
  await readable('停止收音')
  await page.screenshot({path:'.tools/voice-small-on.png'})
  for (const name of ['关闭语音输入','停止收音']) {
    assert(await button(name).evaluate(el=>{
      const r=el.getBoundingClientRect()
      return r.top>=0 && r.bottom<=innerHeight && el.contains(document.elementFromPoint(r.left+r.width/2,r.top+r.height/2))
    }),name+' not reachable at 440x460')
  }
  assert.equal(await page.evaluate(()=>window.mockVoice.wake),'pine')
  await page.evaluate(()=>Object.assign(window.mockVoice,{phase:'ready',id:5,draft:'还有什么奖励',hint:'请打开篝火核对口述草稿，收音已暂停。'}))
  const draft=page.getByRole('textbox',{name:'刚才听到'})
  await draft.waitFor()
  await draft.fill('还有什么奖励没拿？')
  await inspectFocus('填入提问')
  await page.screenshot({path:'.tools/voice-review.png'})
  await button('填入提问').click()
  await page.setViewportSize({width:1050,height:780})
  await page.getByRole('dialog').waitFor({state:'hidden'})
  assert.equal(await page.getByRole('textbox',{name:'和篝火说话'}).inputValue(),'还有什么奖励没拿？')
  assert(!JSON.stringify(session.status()).includes('还有什么奖励没拿'))
  await page.evaluate(()=>Object.assign(window.mockVoice,{phase:'ready',id:6,draft:'别覆盖'}))
  await button('语音输入').click()
  await draft.waitFor()
  assert.equal(await button('填入提问').isDisabled(),true)
  await readable('填入提问')
  await button('丢弃').click()
  await page.getByText('已暂停',{exact:true}).waitFor()
  assert.deepEqual(session.errors,[])
  console.log('Voice: isolated authenticated IPC passed. Synthetic UI opt-in, edit, draft-only, no overwrite passed.')
}
run().finally(()=>session.close()).catch(e=>{console.error(e);process.exitCode=1})
