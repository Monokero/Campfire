// Render the actual review component against a synthetic IPC bridge.
// No speech, clipboard, account, real application instance or network access.
const assert = require('node:assert/strict')
const {chromium} = require('playwright-core')
const fs = require('node:fs')
const { buildSync } = require('esbuild')

async function run() {
  const bundle=buildSync({
    stdin:{loader:'jsx',resolveDir:process.cwd(),contents:`
      import {createRoot} from 'react-dom/client'
      import {VoicePanel} from './src/features/voice'
      createRoot(document.body).render(<VoicePanel
        scope="1:2:3" onDraft={v=>window.sent.push(v)}
        onIntent={a=>window.calls.push(a)} close={()=>{}} />)
    `},
    define:{'process.env.NODE_ENV':'"production"'},
    jsx:'automatic',loader:{'.css':'empty'},bundle:true,write:false,
  })
  const browser=await chromium.launch({channel:'msedge',headless:true})
  try {
    const page=await browser.newPage({viewport:{width:440,height:460}})
    page.setDefaultTimeout(4000)
    const errors=[]
    page.on('pageerror',e=>errors.push(e.message))
    await page.route('**/*',route=>route.abort())
    const style=fs.readdirSync('dist/assets').find(f=>f.endsWith('.css'))
    await page.addStyleTag({path:'dist/assets/'+style})
    await page.evaluate(()=>{
      window.calls=[];window.sent=[]
      const state=window.response={enabled:true,installed:true,wake:'campfire',phase:'ready',id:7,
        hint:'',commands:true,draft:'抗钢复制的装备'}
      window.__TAURI_INTERNALS__={invoke:async(cmd,{scope,control:c})=>{
        if(cmd!=='voice_control'||scope!=='1:2:3') throw Error('unexpected IPC')
        if(c.type==='revise'&&c.id===state.id){
          state.draft=c.text
          state.intent=c.text==='看刚复制的装备'?{type:'read_item'}:
            c.text==='帮我记一下回城换戒指'?{type:'memo',text:'回城换戒指'}:undefined
        } else if(c.type==='discard'&&c.id===state.id){
          Object.assign(state,{id:0,phase:'paused',draft:undefined,intent:undefined})
        } else if(c.type!=='review') throw Error('unexpected control')
        return {...state}
      }}
    })
    await page.addScriptTag({content:bundle.outputFiles[0].text})
    const button=name=>page.getByRole('button',{name,exact:true})
    const draft=page.getByRole('textbox',{name:'刚才听到'})
    await draft.waitFor()
    await page.getByText(/可改为「看看装备」/).waitFor()
    assert.equal(await button('查看已交付装备').count(),0)
    await draft.fill('看刚复制的装备')
    await button('查看已交付装备').waitFor()
    await draft.fill('看看装备吗')
    await button('查看已交付装备').waitFor({state:'detached'})
    await page.waitForFunction(()=>window.response.draft==='看看装备吗')
    await draft.fill('看刚复制的装备')
    await button('查看已交付装备').waitFor()
    assert.deepEqual(await page.evaluate(()=>window.calls),[])
    await page.screenshot({path:'.tools/voice-corrected-item.png'})
    await button('查看已交付装备').click()
    assert.deepEqual(await page.evaluate(()=>window.calls),[{type:'read_item'}])
    await page.evaluate(()=>Object.assign(window.response,{id:8,phase:'ready',
      draft:'帮我记一下回程换戒指',intent:{type:'memo',text:'回程换戒指'}}))
    await button('贴为临时便签').waitFor()
    await draft.fill('帮我记一下回城换戒指')
    await page.waitForFunction(()=>window.response.intent?.text==='回城换戒指')
    assert.equal(await page.evaluate(()=>window.calls.length),1)
    await page.screenshot({path:'.tools/voice-corrected-memo.png'})
    await button('贴为临时便签').click()
    assert.deepEqual(await page.evaluate(()=>window.calls),[{type:'read_item'},{type:'memo',text:'回城换戒指'}])
    assert.deepEqual(await page.evaluate(()=>window.sent),[])
    assert.deepEqual(errors,[])
    console.log('Voice review at 440x460: edited commands matched, stale actions hidden, manual item/memo confirmation only, no chat or network.')
  } finally { await browser.close() }
}
run().catch(e=>{console.error(e);process.exitCode=1})
