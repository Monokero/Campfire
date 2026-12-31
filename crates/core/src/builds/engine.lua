-- Only this application-owned driver is handed to luaL_loadbuffer. The
-- third argument is JSON data. No user value is included in Lua source.
local files, utf8api, payload = ...
local compile = loadstring
local cache = { bit=bit, ["lua-utf8"]=utf8api, jit=jit }
local tree = "TreeData/1_0/tree.lua"

local function trusted(name)
    local source = files[name]
    if not source or not name:match("%.lua$") then return nil, "missing component" end
    if source:byte(1)==35 then source=source:gsub("^#[^\n]*\n","\n") end
    return compile(source, "@"..name)
end

local function import(name)
    if cache[name]~=nil then return cache[name] end
    local path=name:gsub("%.","/")
    local f=trusted(path..".lua") or trusted("lua/"..path..".lua") or trusted("lua/"..path.."/init.lua")
    if not f then error("missing component") end
    cache[name]=true
    cache[name]=f(name) or true
    return cache[name]
end

local function read(name,mode)
    if mode and mode~="r" and mode~="rb" then return nil,"read-only" end
    if name~="manifest.xml" and name~=tree then return nil end
    return {read=function()return files[name]end,close=function()end}
end

arg={}
os={clock=os.clock,time=os.time,date=os.date,difftime=os.difftime,getenv=function()end}
io={open=read,read=function()end}
debug,package,ffi,load,getfenv,setfenv,newproxy,module=nil,nil,nil,nil,nil,nil,nil,nil
loadfile=trusted
loadstring=function(data)
    if data=="b=0b0" then return function() end end -- Constant LuaJIT version probe
    assert(data==files[tree], "blocked source")
    return trusted(tree)
end
dofile=function(name)
    local value=assert(trusted(name))()
    if name=="Launch.lua" then
        launch.CheckForUpdate=function()end
        launch.DownloadPage=function()error("network disabled")end
    end
    return value
end
require=import
print=function()end

dofile("HeadlessWrapper.lua")
assert(build and not launch.promptMsg)
local json=require("dkjson")
local input=assert(json.decode(payload))
local function verify(flag,code)
    if not flag then error(code,0) end
end

-- Upstream 0.28.0 flags exactly these two lines together on a fixed Oro's
-- Sacrifice. A static non-weapon comparison is permitted only with the same
-- exceptions on every pass, explicitly announced to the player.
local function checkMods(item,slot,changed,activeHand)
    local lines,unknown={},{}
    for _,kind in ipairs({"buffModLines","enchantModLines","runeModLines","implicitModLines","explicitModLines"}) do
        for _,line in ipairs(item[kind] or {}) do
            if line.extra then unknown[#unknown+1]=line.line end
            lines[#lines+1]=line.line
        end
    end
    if #unknown>0 then
        verify(activeHand and slot~=changed
            and item.name=="Oro's Sacrifice, Twilight Longsword"
            and item.baseName=="Twilight Longsword" and item.rarity=="UNIQUE"
            and #unknown==2 and unknown[1]=="Bejewelled"
            and unknown[2]=="Gain 1 Frenzy Charge every 1 second while at maximum Sacrificial Flame","MOD")
    end
    return lines,#unknown>0
end

local function checkItems(env, sample)
    local limited=false
    local expected=sample.check
    local active=build.itemsTab.activeItemSet
    local player=env.player
    local suffix=({""," Swap"," Set 3"})[expected.weaponSet]
    for slot,id in pairs(expected.slots) do
        local item=build.itemsTab.items[id]
        verify(active[slot] and active[slot].selItemId==id and item and item.base, "ITEM")
        local weapon=slot:match("^(Weapon [12])")
        local isMain=weapon and slot==weapon..suffix
        local real=player.itemList[weapon or slot]
        if isMain or slot:match("^Ring [12]$") or slot=="Boots" or slot=="Helmet" or slot=="Gloves"
            or slot=="Body Armour" or slot=="Amulet" or slot=="Belt" then
            verify(real and real.id==id, "INACTIVE")
        end
        -- Unselected alternate sets do not inherit the two-line exception
        -- for the active sword. Validate the selected item ID above first.
        local lines,skipped=checkMods(item,slot,sample.slot,isMain)
        limited=limited or skipped
        if sample.slot==slot then
            verify(real and real.id==id,"INACTIVE")
            local kind=slot:match("^Ring [12]$") and "Ring" or slot
            verify(real.type==kind,"INACTIVE")
            for stat,value in pairs(sample.defences or {}) do
                verify(real.armourData and real.armourData[stat]==value,"DEFENCE")
            end
            if sample.mods and #sample.mods>0 then
                verify(#lines==#sample.mods,"MOD")
                for i,raw in ipairs(sample.mods) do verify(lines[i]==raw,"MOD") end
            end
            if real.requirements and real.requirements.level then
                verify(real.requirements.level<=expected.level,"LEVEL")
            end
        end
    end
    for slot,item in pairs(player.itemList) do
        local _,skipped=checkMods(item,slot,sample.slot,slot=="Weapon 1" or slot=="Weapon 2")
        limited=limited or skipped
    end
    return limited
end

local function calculate(sample)
    if GlobalCache and GlobalCache.cachedData then wipeGlobalCache() end
    loadBuildFromXML(sample.xml, "Campfire")
    verify(not launch.promptMsg,"BUILD")
    runCallback("OnFrame")
    verify(not launch.promptMsg and build.targetVersion==liveTargetVersion,"BUILD")
    local expected=sample.check
    local env=assert(build.calcsTab.mainEnv)
    local stats=assert(build.calcsTab.mainOutput)
    local main=env.player.mainSkill
    local skill=main and main.activeEffect and main.activeEffect.grantedEffect
    verify(skill and skill.id and skill.name and skill.name==expected.skill,"SKILL")
    verify(expected.skillId=="" or expected.skillId==skill.id,"SKILL")
    verify(build.mainSocketGroup==expected.mainGroup,"GROUP")
    verify(build.spec.curClassName==expected.class and build.characterLevel==expected.level
        and build.spec.curAscendClassName==expected.ascendancy,"CLASS")
    verify(build.treeTab.activeSpec==expected.activeSpec and build.spec.treeVersion=="1_0","TREE")
    for _,node in ipairs(expected.nodes) do verify(build.spec.allocNodes[node],"TREE") end
    verify(build.itemsTab.activeItemSetId==expected.activeItems and
        build.itemsTab.activeItemSet.weaponSet==expected.weaponSet,"ITEMSET")
    verify(build.skillsTab.activeSkillSetId==expected.activeSkills,"SKILLSET")
    verify(build.configTab.activeConfigSetId==expected.activeConfig,"CONFIGSET")
    local cfg=build.configTab.input
    for key,value in pairs(expected.config) do
        verify(build.configTab.varControls[key] and cfg[key]==value,"CONFIG")
    end
    local limited=checkItems(env,sample)
    local items=env.player.itemList
    local first,second=items["Weapon 1"],items["Weapon 2"]
    local function weapon(item) return item and item.baseName or "" end
    local conditions={oroLimited=limited,
        level=build.characterLevel,class=build.spec.curClassName,ascendancy=build.spec.curAscendClassName,
        tree=build.spec.treeVersion,version=launch.versionNumber,
        skill=skill.name,skillId=skill.id,skillLevel=main.activeEffect.level,
        monsterLevel=env.enemyLevel or cfg.enemyLevel,boss=tostring(cfg.enemyIsBoss or "None"),
        weaponSet=build.itemsTab.activeItemSet.weaponSet,
        weapon1=weapon(first),weapon2=weapon(second),
        dual=not not (first and second and first.base.weapon and second.base.weapon),
        flames=main.skillModList:Sum("BASE",nil,"Multiplier:SacrificialFlame")
    }
    local metrics={
        life=stats.Life,availableLife=stats.LifeUnreserved,energyShield=stats.EnergyShield,
        armour=stats.Armour,evasion=stats.Evasion,block=stats.EffectiveBlockChance,
        movement=stats.EffectiveMovementSpeedMod and (stats.EffectiveMovementSpeedMod-1)*100,
        totalDps=stats.TotalDPS,combinedDps=stats.CombinedDPS,effectiveLife=stats.TotalEHP,
        physicalHit=stats.PhysicalMaximumHitTaken,fireHit=stats.FireMaximumHitTaken,
        fireResist=stats.FireResist,coldResist=stats.ColdResist,
        lightningResist=stats.LightningResist,chaosResist=stats.ChaosResist,
        selfHit=stats.SelfHitDamage,regen=stats.LifeRegenRecovery,
        leech=stats.LifeLeechGainRate,speed=stats.Speed,
        strength=stats.Str,dexterity=stats.Dex,intelligence=stats.Int,
        reqStr=stats.ReqStr,reqDex=stats.ReqDex,reqInt=stats.ReqInt,
    }
    return {conditions=conditions, metrics=metrics}
end

local function run()
    local rows={calculate(input.base)}
    if input.change then
        rows[2]=calculate(input.change)
        rows[3]=calculate(input.base)
    end
    return rows
end
local ok,rows=pcall(run)
if not ok then
    -- Never echo a Lua error containing part of an imported document.
    if type(rows)=="string" and rows:match("^[A-Z]+$") then return rows end
    return "BUILD"
end
return json.encode(rows)
