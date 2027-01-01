// npm run build && cargo build -p campfire-core && node scripts/voice-download-smoke.cjs target/debug
// Optional: replay the progress.jsonl generated from real controlled archive transfers:
//   $env:CAMPFIRE_QA_VOICE_SOURCE=(Resolve-Path '.tools/voice').Path   # two pinned *.tar.bz2
//   $env:CAMPFIRE_DATA_DIR=Join-Path $PWD '.tools/voice-qa-slow'      # unique, must not exist
//   $env:CAMPFIRE_QA_VOICE_CASE='slow'
//   cargo test -p campfire-core voice_download_lab -- --ignored --nocapture --test-threads=1
//   node scripts/voice-download-smoke.cjs target/debug .tools/voice-qa-slow/progress.jsonl
// Other offline scenarios: cancel, recovery, damaged, preserve, cache, corrupt_cache,
// retry, timeout, disk, http, extract, concurrent, resume, bad_range, ignored_range,
// range_reset. Use a fresh directory each run.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const path = require('node:path')
const { createSession } = require('./headless-workbench.cjs')
const session = createSession(process.argv[2] || 'target/debug')
const trace = process.argv[3] ? fs.readFileSync(process.argv[3],'utf8').trim().split(/\r?\n/).map(s=>JSON.parse(s)) : []
const empty = {enabled:false,installed:false,commands:false,wake:'campfire',phase:'off',hint:'语音输入已关闭。',id:0}
const install = { ...empty,phase:'installing',hint:'正在安装离线语音包，完成后不会自动开麦。'}
const sample={stage:'downloading',part:'model',attempt:1,bytes:87115239,total:180476358,percent:48,bps:409600}
const steady=trace.find(s=>s.progress?.part==='model'&&s.progress?.etaSeconds)||
  {...install,progress:{...sample,etaSeconds:228}}
const starting=trace.find(s=>s.progress?.part==='model'&&s.progress?.bps&&!s.progress.etaSeconds)||
  {...install,progress:sample}
const output='.tools/voice-ui'
fs.mkdirSync(output,{recursive:true})
async function run(){
  await session.start()
  const page=await session.open({width:440,height:460})
  const button=name=>page.getByRole('button',{name,exact:true})
  const panel=page.locator('.voice-panel')
  async function checkStatus(label) {
    await panel.locator('.voice-phase').getByText(label,{exact:true}).waitFor()
    await page.keyboard.press('Escape')
    await panel.waitFor({state:'detached'})
    const mic=button('语音输入')
    const tip=page.getByRole('tooltip',{name:'语音输入 · '+label,exact:true})
    await mic.hover()
    await tip.waitFor()
    await page.mouse.move(1,1)
    await mic.focus()
    await page.keyboard.press('Shift+Tab')
    await page.keyboard.press('Tab')
    await tip.waitFor()
    await mic.click()
    await panel.waitFor()
  }
  await page.evaluate(({empty,starting})=>{
    const original=window.__TAURI_INTERNALS__.invoke
    window.voiceTest={state:empty,actions:[]}
    window.__TAURI_INTERNALS__.invoke=async (cmd,args)=>{
      if(cmd!=='voice_control')return original(cmd,args)
      const v=window.voiceTest
      const c=args.control.type
      if(c==='status'||c==='review')return v.state
      v.actions.push(c)
      if(c==='install')v.state=starting
      if(c==='cancel_install')v.state={...empty,hint:'安装已取消。已校验的完整下载可在重试时复用。'}
      return v.state
    }
  },{empty,starting})
  const state=next=>page.evaluate(next=>{window.voiceTest.state=next},next)
  async function shot(label,operation){
    const op=button(operation)
    await op.waitFor()
    await page.mouse.move(1,1)
    await op.evaluate(b=>Promise.allSettled(b.getAnimations().map(a=>a.finished)))
    const bounds=await op.evaluate(b=>{
      const p=b.closest('.voice-panel')
      const box=b.getBoundingClientRect()
      return {fit:p.scrollWidth<=p.clientWidth+1&&b.scrollWidth<=b.clientWidth+1,
        visible:box.top>=0&&box.left>=0&&box.bottom<=innerHeight&&box.right<=innerWidth,
        uncovered:b.contains(document.elementFromPoint(box.x+box.width/2,box.y+box.height/2))}
    })
    assert.deepEqual(bounds,{fit:true,visible:true,uncovered:true},label)
    await page.screenshot({path:path.join(output,label+'.png')})
  }
  await button('语音输入').click()
  await button('下载并校验 · 181 MB').click()
  await page.getByText('正在下载 · 语音模型').waitFor()
  assert(!/预计|NaN|Infinity|100%/.test(await panel.innerText()))
  await shot('440-unknown','取消安装')
  await state({...install,progress:{...sample,stage:'connecting',attempt:2,bps:undefined,retryCode:'V-INTERRUPTED'}})
  await page.getByText('正在重连 · 语音模型').waitFor()
  assert.match(await panel.innerText(),/上次中断 \[V-INTERRUPTED\]/)
  await shot('440-retry','取消安装')
  await state(steady)
  await page.getByText(/预计还需/).waitFor()
  await shot('440-cancel','取消安装')
  await page.keyboard.press('Escape')
  await panel.waitFor({state:'detached'})
  await button('语音输入').click()
  await page.getByText(/预计还需/).waitFor()
  await page.setViewportSize({width:680,height:620})
  await shot('680-speed','取消安装')
  await button('取消安装').click()
  await page.getByText(/安装已取消/).waitFor()
  await state({...empty,phase:'error',installFailed:true,hint:'下载中断，请重试或使用离线包。 [V-INTERRUPTED]'})
  await checkStatus('安装未完成')
  await button('重试安装').waitFor()
  await shot('680-error','重试安装')
  await page.setViewportSize({width:440,height:460})
  await shot('440-error','重试安装')
  const invalid={...empty,phase:'error',installed:true,hint:'语音包校验未通过，请重新安装。 [V-HASH]'}
  await state({...invalid,installFailed:true})
  await checkStatus('重新安装未完成')
  await page.getByText(/可尝试使用原有语音包/).waitFor()
  assert.match(await panel.innerText(),/V-HASH/)
  await shot('440-previous','开启语音输入')
  await shot('440-reinstall','重新安装')
  await state({...invalid,installFailed:false})
  await checkStatus('语音包校验未通过')
  assert(!/可尝试使用原有语音包/.test(await panel.innerText()))
  await state({...invalid,installFailed:false,hint:'麦克风不可用。'})
  await checkStatus('语音不可用')
  assert(!/可尝试使用原有语音包/.test(await panel.innerText()))
  await state({...empty,phase:'error',installFailed:true,hint:'下载中断，请重试或使用离线包。 [V-INTERRUPTED]'})
  await button('重试安装').click()
  await page.getByText('正在下载 · 语音模型').waitFor()
  await state({...install,progress:{...sample,stage:'extracting',bps:undefined,bytes:sample.total,percent:99}})
  await page.getByText('正在解压 · 语音模型').waitFor()
  assert(!/预计|KB\/s|100%/.test(await panel.innerText()))
  await state({...empty,installed:true,hint:'已校验离线语音包，可以手动开启语音。'})
  await button('开启语音输入').waitFor()
  assert(!/重试安装|V-INTERRUPTED/.test(await panel.innerText()))
  await shot('440-recovered','开启语音输入')
  await page.setViewportSize({width:680,height:620})
  await shot('680-recovered','开启语音输入')
  await state(install) // Older daemon: no progress/cancellation support.
  await button('安装中…').waitFor()
  assert.equal(await button('取消安装').count(),0)
  assert.deepEqual(await page.evaluate(()=>window.voiceTest.actions),['install','cancel_install','install'])
  assert.deepEqual(session.errors,[])
  console.log('Voice download: 440x460 and 680x620 passed, no forced start, no fabricated ETA, old daemon compatible.')
}
run().finally(()=>session.close()).catch(e=>{console.error(e);process.exitCode=1})
