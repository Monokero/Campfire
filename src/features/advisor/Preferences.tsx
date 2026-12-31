import { useState } from 'react'
import { Check, ChevronRight, Trash2 } from 'lucide-react'
import { IconButton } from '../../Controls'
import type { Field, Op, State } from './api'

const choices: [Field,string,string[] | string][] = [
  ['ascendancy', '升华', '例如武器大师'],
  ['skill', '主技能', '例如火闪'],
  ['weapon', '持武', '例如双持'],
  ['style', '玩法', ['近战','远程','法术','召唤']],
  ['goal', '场景', ['刷图','首领','兼顾']],
  ['budget', '预算', '例如 10'],
]

export function Amount({label,value,onChange}:{label:string;value:string;onChange:(v:string)=>void}) {
  const amount=value.replace(/[^0-9.]/g,'')
  const current=value.slice(amount.length)
  const [fallback,choose]=useState('神圣石')
  const currency=current||fallback
  return <div className="advisor-money">
    <input aria-label={label} placeholder="金额" inputMode="decimal" maxLength={9} value={amount}
      onChange={e => {const n=e.target.value; if(/^\d{0,6}(?:\.\d{0,2})?$/.test(n)) onChange(n?n+currency:'')}}/>
    <select aria-label={label+'单位'} value={currency} onChange={e=>{choose(e.target.value);if(amount)onChange(amount+e.target.value)}}>
      <option>神圣石</option><option>崇高石</option><option>混沌石</option>
    </select>
  </div>
}

type Props = {state: State; busy:boolean; run:(op:Op)=>Promise<State|undefined>}
export function Preferences({state:s, busy, run}:Props) {
  const [editing,edit]=useState<Field>()
  const [value,set]=useState('')
  async function save(field:Field,text:string,persist:boolean) {
    const next=await run({type:'preference',field,value:text,persist})
    if(next&&!next.error)edit(undefined)
  }
  return <div className="advisor-prefs">
    <p>{s.stable?'只在本机记住你明确保存的项目。':'暂未确认角色，仅能用于当前话题。'} 偏好随分析预览，不随搜索发送。修改会清除旧顾问问答。</p>
    {choices.map(([field,title,options])=>{
      const saved=s.saved[field], current=s.facts[field]
      return <div key={field}>
        <div className="advisor-row">
          <button className="advisor-edit" aria-label={'修改'+title} onClick={()=>{
            set(current); edit(editing===field?undefined:field)
          }}><span>{title}</span><strong>{current||'未指定'}</strong>
            {current && <small>{current===saved?'本机':'本话题'}</small>}<ChevronRight/></button>
          {(current||saved) && <IconButton label={'清除'+title} disabled={busy} onClick={()=>void save(field,'',!!saved)}><Trash2/></IconButton>}
        </div>
        {editing===field && <div className="advisor-option">
          {field==='budget'?<Amount label="角色预算" value={value} onChange={set}/>:
            Array.isArray(options)?<div className="advisor-row">
              {options.map(v=><button key={v} aria-pressed={v===value} onClick={()=>set(v)}>{v}</button>)}
            </div>:<input autoFocus aria-label={title} placeholder={options} value={value} maxLength={24}
              onChange={e=>set(e.target.value)}/>}
          <small>{saved && '本机已存「'+saved+'」。'}只写玩法信息，不填角色名或隐私。</small>
          <div className="buttons">
            <button disabled={busy||!value.trim()} onClick={()=>void save(field,value,false)}>仅本话题</button>
            {s.stable&&<button className="primary" disabled={busy||!value.trim()} onClick={()=>void save(field,value,true)}><Check/>记住这项</button>}
          </div>
        </div>}
      </div>
    })}
  </div>
}
