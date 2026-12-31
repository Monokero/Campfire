// No live directory, installed app, real profile, microphone, game or clipboard.
// Scope uses the ordinary status view. Only this harness reads the test token.
const assert = require('node:assert/strict')
const net = require('node:net')
const path = require('node:path')
const fs = require('node:fs')
const { createSession, delay } = require('./headless-workbench.cjs')

const cnRing = [
  '物品类别：戒指', '稀有度：稀有', '霜火', '红玉戒指', '--------', '需求：', '等级：32',
  '--------', '物品等级：82', '--------', '火焰抗性 +30%', '--------', '+29 生命上限',
  '攻击附加 22 - 38 火焰伤害',
].join('\r\n')

const demo = '<PathOfBuilding2><Build level="82" className="Duelist" ascendClassName="Master at Arms" targetVersion="0_1" mainSocketGroup="1"><PlayerStat stat="Life" value="999999"/></Build>' +
  '<Tree activeSpec="1"><Spec treeVersion="1_0" classId="3" ascendClassId="1" nodes="1,2,3"/></Tree>' +
  '<Items activeItemSet="1"><Item id="2">\nRarity: RARE\nDemo\nRuby Ring\nItem Level: 82\nImplicits: 1\n+23% to Fire Resistance\n+48 to maximum Life\n</Item>' +
  '<ItemSet id="1" weaponSet="1"><Slot name="Ring 1" itemId="2"/></ItemSet></Items>' +
  '<Skills activeSkillSet="1"><SkillSet id="1"><Skill enabled="true"><Gem nameSpec="Infernal Step" enabled="true"/></Skill></SkillSet></Skills>' +
  '</PathOfBuilding2>'

function harness(bin, session) {
  const qa = session || createSession(bin)
  process.env.TEMP = process.env.TMP = qa.dir
  let scope
  function current() {
    const s = qa.status()
    return [s.session, s.campaign.profile, s.campaign.revision, s.chat?.revision ?? 0].join(':')
  }
  async function start() {
    await qa.start()
    scope = current()
  }
  function call(op, selected = scope, pins = false, workdir = qa.dir) {
    const name = (pins ? 'pins' : 'builds') + '-endpoint.json'
    const ep = JSON.parse(fs.readFileSync(path.join(workdir, name)))
    const bytes = Buffer.from(JSON.stringify({ token: ep.token, scope: selected, op, ...(pins ? { anchor: null } : {}) }))
    const size = Buffer.alloc(4)
    size.writeUInt32LE(bytes.length)
    return new Promise((resolve, reject) => {
      const socket = net.connect(ep.port, '127.0.0.1')
      socket.setTimeout(6000, () => socket.destroy(new Error('isolated BD timeout')))
      socket.on('error', reject)
      socket.on('connect', () => socket.write(Buffer.concat([size, bytes])))
      const chunks = []
      socket.on('data', (chunk) => chunks.push(chunk))
      socket.on('end', () => {
        try {
          const raw = Buffer.concat(chunks)
          assert.equal(raw.readUInt32LE(), raw.length - 4)
          const reply = JSON.parse(raw.subarray(4).toString())
          if (reply.type === 'error') return reject(new Error(reply.message))
          assert.equal(reply.type, 'state')
          resolve(reply.state)
        } catch (e) { reject(e) }
      })
    })
  }
  async function finish(op, wait = 50000, observe = () => {}) {
    let value = await call(op)
    const start = Date.now()
    while (value.job) {
      assert(Date.now() - start < wait, 'timed out')
      observe(value.job)
      await delay(120)
      value = await call({ type: 'status' })
    }
    return value
  }
  return { qa, start, current, call, finish }
}

module.exports = { harness, cnRing, demo }
