import { useEffect, useRef, useState } from 'react'
import { BookOpen, Brain, Check, ChevronRight, Eraser, ExternalLink, Globe, Scan, Search, Trash2 } from 'lucide-react'
import { Dialog, IconButton } from '../../Controls'
import { type Material, type Op, type State, type Usage, keywords, request } from './api'
import { Amount, Preferences } from './Preferences'
import './advisor.css'

type Props = {
  scope: string
  close: () => void
  onDraft?: (text:string) => void
  draftBusy?: boolean
  material?: Material
  initialQuery?: string
  initialQuestion?: string
  fromBuild?: boolean
  ordinary?: () => void
  select?: (question: string) => void
  settings?: () => void
}

const pages=['分析','查攻略','角色偏好'] as const
type Page = typeof pages[number]
export function AdvisorPanel(props:Props) {
  return <Review key={props.scope} {...props}/>
}
const fail='暂时无法连接顾问，请核对工作台与后台版本。'
function Review({scope, close, material, initialQuery, initialQuestion, ordinary, select, settings, fromBuild}:Props) {
  const [tab,choose]=useState<Page>(initialQuery?'查攻略':'分析')
  const [s,update]=useState<State>()
  const [error,warn]=useState('')
  const [query,search]=useState(keywords(initialQuery??''))
  const [question,ask]=useState(initialQuestion || (material?.kind==='crop'?'这张图里哪些信息值得注意？':material?'比较所选属性，值得换吗？':''))
  const [price,quote]=useState('')
  const [context,attach]=useState(!fromBuild)
  const [picked,pick]=useState<string[]>([])
  const [region,setRegion]=useState('')
  const [version,setVersion]=useState('')
  const [image,show]=useState<string>()
  const [ready,mark]=useState(false)
  const [busy,lock]=useState(false)
  const content=useRef<HTMLDivElement>(null)
  const active=useRef(false)
  const serial=useRef(0)
  const submitted=useRef('')
  const alive=useRef(true)
  const running=useRef(false)
  const previewed=useRef('')
  const matches=useRef('')
  const [when,tick]=useState(Date.now)
  function top(){requestAnimationFrame(()=>content.current?.scrollTo({top:0}))}
  async function run(op:Op){
    const foreground=op.type!=='status'
    if(active.current&&!foreground) return
    active.current=true
    const id=++serial.current
    if(foreground) {lock(true);warn('')}
    try{
      const next=await request(scope,op)
      if(!alive.current||id!==serial.current)return
      update(next)
      if(next.image){show(next.image);mark(false)}
      if(!next.material?.image){show(undefined);mark(false)}
      if(!next.material)quote('')
      if(next.query!==matches.current){matches.current=next.query;pick([]);setRegion('');setVersion('')}
      if(next.plan && (op.type==='analyze'||op.type==='search')) previewed.current=next.plan.id
      if(next.working && op.type==='confirm' && !next.plan) pick([])
      if(next.working && op.type==='confirm') submitted.current=op.id
      if(running.current&&!next.working&&!next.error&&next.turns.at(-1)?.id===submitted.current)ask('')
      if(running.current&&!next.working || foreground && op.type!=='open_source') top()
      running.current=next.working
      return next
    }catch(e){
      if(alive.current&&id===serial.current)warn(typeof e==='string'&&/^[\p{Script=Han}]/u.test(e)?e:fail)
    }finally{if(id===serial.current){active.current=false;if(alive.current&&foreground)lock(false)}}
  }
  useEffect(()=>{
    alive.current=true
    void run(material?{type:'preview',ticket:material.ticket}:{type:'status'})
    const id=window.setInterval(()=>{tick(Date.now());void run({type:'status'})},850)
    return ()=>{alive.current=false;window.clearInterval(id)}
  },[scope])
  function dismiss(action?:()=>void){
    alive.current=false
    void request(scope,{type:'close'}).catch(()=>{})
    close();action?.()
  }
  const sources=s?.sources.filter(row=>picked.includes(row.id))??[]
  const filtered=s?.sources.filter(row=>(!region||row.region===region)&&(!version||row.patch===version))??[]
  const plan=s?.plan
  const analysis=tab==='分析'
  const latest=s?.turns.at(-1)
  const imageOk=!plan?.image || (ready && !!image)
  const seconds=Math.max(0,Math.ceil(((s?.material?.until??0)-when)/1000))
  const blocked=busy||!!s?.working
  const valid=analysis?!!question.trim()&&(!s?.material?.image||ready):query.trim().length>=2&&query.length<=120
  function open(view:Page) {choose(view);top()}
  const crop=s?.material?.image && image ? <img className="adv-crop" src={'data:image/png;base64,'+image} alt="待确认的裁图"
    onLoad={()=>mark(true)} onError={()=>{mark(false);warn('裁图未正确显示，请重新选择。')}}/> : null
  const normal=ordinary&&<button className="text-button" onClick={()=>dismiss(ordinary)}>转普通提问</button>

  return <Dialog title="图文顾问" icon={<Brain/>} close={()=>dismiss()}
    headerAction={s&&!plan&&!s.working&&!!(s.turns.length||s.query||s.material)&&
      <IconButton label="清除顾问材料和问答" onClick={()=>void run({type:'clear'}).then(()=>{pick([]);ask('');search('')})}><Eraser/></IconButton>}>
    <div className="advisor">
      {!plan&&!s?.working&&<div className="adv-tabs" role="group" aria-label="顾问功能">
        {pages.map(p=><button key={p} aria-pressed={tab===p} onClick={()=>open(p)}>{p}</button>)}
      </div>}
      {plan&&<div className="adv-summary"><strong>{plan.search?'DeepSeek · 网页检索':'DeepSeek Flash · 图文分析'}</strong>
        {!plan.search&&<p>{plan.scope_label}</p>}</div>}
      <div className="adv-scroll" ref={content}>
        {(error||s?.error)&&<p className="warning" role="alert">{error||s?.error}</p>}
        {!s&&!error&&<p>正在连接本机顾问…</p>}
        {s&&(!s.error&&!s.working&&!plan&&s.notice)&&<p role="status">{s.notice}</p>}
        {s&&(!s.enabled&&tab!=='角色偏好')&&<div className="adv-alert">
          <p>图文和查攻略需要启用 DeepSeek。当前没有外发。</p>
          {settings&&<button onClick={()=>dismiss(settings)}>去模型设置<ChevronRight/></button>}
        </div>}
        {s?.working?<div role="status" className="adv-empty"><Globe/>正在等待 DeepSeek…<p>可以停止等待，已发出的请求可能计费。</p></div>:
        plan?<section className="adv-plan">
          <p>{plan.search?'只发下列关键词。返回非空结果时每次 0.005 元。':'请滚动核对全部内容。另附固定答题规则，按输入输出 token 计费。'}</p>
          {plan.image&&<>{crop}<p className="warning">将发送这张裁图，请检查是否含角色名或隐私。追问不会重发原图。</p></>}
          <pre>{plan.text}</pre>
          <small>授权只用一次。取消后可修改，失败不会自动重试。</small>
        </section>:
        s&&tab==='角色偏好'?<Preferences state={s} busy={busy} run={run}/>:
        s&&analysis?<>
          {s.turns.length>1&&<details><summary>前 {s.turns.length-1} 轮问答</summary>
            {s.turns.slice(0,-1).map((turn,i)=><article key={i}><strong>{turn.question}</strong><p>{turn.answer}</p></article>)}
          </details>}
          {latest&&<article className="adv-answer">
            <strong>{latest.question}</strong><p>{latest.answer}</p>
            {latest.evidence&&<details><summary>本轮依据</summary><pre>{latest.evidence}</pre></details>}
            {latest.partial&&<small>回复不完整，不会带入后续问题。</small>}
          </article>}
          {s.material?<article>
            <div className="advisor-row"><strong>{s.material.image?'已选裁图':'已选装备属性'}</strong>
              <small>{seconds} 秒后失效</small>
              <IconButton label="移除材料并清除相关问答" onClick={()=>void run({type:'forget_material'})}><Trash2/></IconButton>
            </div>
            {crop}<pre>{s.material.label}</pre>
            {(s.material.image||s.material.label.includes('候选「'))&&<div className="advisor-row">
              <small>候选报价（选填）</small><Amount label="候选报价" value={price} onChange={quote}/>
            </div>}
          </article>:select&&<button className="adv-link" onClick={()=>dismiss(()=>select(question))}><Scan/>选择装备或裁图<ChevronRight/></button>}
          {sources.length>0&&<button className="adv-link" onClick={()=>open('查攻略')}><BookOpen/>已选 {sources.length} 条检索摘要<ChevronRight/></button>}
          {Object.values(s.facts).some(Boolean)&&<button className="adv-link" onClick={()=>open('角色偏好')}>
            <span>{Object.values(s.facts).filter(Boolean).join(' · ')}</span><ChevronRight/></button>}
          {fromBuild && <small>BD 顾问带来的文字可以修改。请核对适用条件，预览后再决定是否发送。</small>}
          <textarea aria-label="顾问问题" rows={fromBuild ? 5 : 2} maxLength={320} placeholder={latest?'追问，例如刚才那件和现在的相比呢？':'想分析什么？例如我用双持，刷图缺什么？'}
            value={question} onChange={e=>ask(e.target.value)}/>
          {s.turns.some(t=>!t.partial)&&<label><input type="checkbox" checked={context} onChange={e=>attach(e.target.checked)}/>接着本话题最近两轮问答，原图不重发</label>}
          <small>{sources.length?'会带上选择的摘要。':'只分析当前资料，不会自动查网页。'} 先预览，再决定是否发送。</small>
        </>:s&&<>
          <textarea aria-label="公开检索词" className={s.query?'adv-query':''} rows={s.query?1:2} maxLength={120} placeholder="例如 流放之路降临 武器大师 火闪打 国服"
            value={query} onChange={e=>search(e.target.value)}/>
          {(!s.query||s.query!==query)&&<p>只把检索词发给 DeepSeek，附上「国服」和版本可缩小范围。请勿填入账号或私密内容。</p>}
          {query.length>120&&<small className="warning">请缩短到 120 字内。</small>}
          {s.query&&<><small>{s.searched} 查询 · {s.query===query?'最多选 3 条摘要，请核对区服和版本':s.query}</small>
            {s.sources.length>0&&<>
              <div className="adv-filters">
                <select aria-label="筛选区服" value={region} onChange={e=>{pick([]);setRegion(e.target.value)}}>
                  <option value="">全部区服</option>
                  {[...new Set(s.sources.map(row=>row.region))].map(value=><option key={value}>{value}</option>)}
                </select>
                <select aria-label="筛选版本" value={version} onChange={e=>{pick([]);setVersion(e.target.value)}}>
                  <option value="">全部版本</option>
                  {[...new Set(s.sources.map(row=>row.patch))].map(value=><option key={value}>{value}</option>)}
                </select>
              </div>
              {!filtered.length&&<small>当前条件没有匹配的摘要，请调整筛选。</small>}
            </>}
            {filtered.map(row=><article key={row.id} className="adv-source">
              <label><input type="checkbox" checked={picked.includes(row.id)} disabled={picked.length>=3&&!picked.includes(row.id)}
                onChange={e=>pick(e.target.checked?[...picked,row.id]:picked.filter(id=>id!==row.id))}/>{row.title}</label>
              <small>{row.region} · {row.patch} · {row.date}</small>
              <p>{row.excerpt}</p>
              <button className="text-button" title={row.url} aria-label={'打开来源 '+row.domain} onClick={()=>void run({type:'open_source',id:row.id})}>
                <ExternalLink/>{row.domain}</button>
            </article>)}
          </>}
          <UsagePanel usage={s.usage}/>
        </>}
      </div>
      {s&&tab!=='角色偏好'&&<footer>
        {s.working?<button onClick={()=>void run({type:'cancel'})}>停止等待</button>:
        plan?<><button disabled={busy} onClick={()=>void run({type:'cancel'})}>修改</button>
          <button className="primary" disabled={!imageOk||busy||plan.until<=when||!!error||previewed.current!==plan.id}
            onClick={()=>void run({type:'confirm',id:plan.id})}><Check/>{plan.search?'确认检索一次':'确认发送一次'}</button></>:
        <>{!analysis&&normal}
          {!analysis&&sources.length>0&&<button onClick={()=>{
            if(!question.trim())ask((s.query||'')+'，这些资料说法是否一致？区分版本，列出依据。')
            open('分析')
          }}>分析所选 ({sources.length})</button>}
          <button className="primary" disabled={blocked||!s.enabled||!valid} onClick={()=>void run(analysis?
            {type:'analyze',question,price,context,sources:sources.map(r=>r.id),material:s.material?.id,turns:s.turns.filter(t=>!t.partial).map(t=>t.id)}:{type:'search',query})}>
            {analysis?<Brain/>:<Search/>}{analysis?'预览发送内容':'预览检索'}</button></>}
      </footer>}
    </div>
  </Dialog>
}

function UsagePanel({usage}: {usage: Usage}) {
  return <details><summary>检索用量 · 近 7 天有结果 {usage.week.paid} 次</summary>
    <div className="adv-count"><span>区间</span><span>有结果</span><span>无结果</span><span>失败</span><span>未知</span>
      {(['today','week','total'] as const).map((name,i)=><div key={name}>
        <span>{['今天','近7天','累计'][i]}</span>
        {(['paid','empty','failed','unknown'] as const).map(field=><span key={field}>{usage[name][field]}</span>)}
      </div>)}
    </div>
    <p>每次有结果 0.005 元。检索不计入模型 token，分析用量见模型设置。中断后计费以官方账单为准。</p>
    {usage.warning&&<p className="warning">本机统计不可保存或读取，数字可能不完整。</p>}
  </details>
}
