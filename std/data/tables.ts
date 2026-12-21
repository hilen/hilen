import {readFileSync, writeFileSync} from "node:fs"

const root = "target/text-data/"
const lines = (file: string) => readFileSync(root + file, "utf8").split(/\r?\n/).map(line => line.split("#")[0].trim()).filter(Boolean)
const hex = (s: string) => parseInt(s, 16)
const count = 0x110000
const props = new Uint32Array(count)
props.fill(1)
const excluded = new Set<number>()
const decomposed: number[] = [0]
const pairs: number[][] = []
function ranges(file: string, use: (a: number,b: number,property: string) => void) {
    for (const row of lines(file)) {
        const [range,property] = row.split(";").map(s => s.trim())
        const [a,b = a] = range.split("..").map(hex)
        use(a,b,property)
    }
}
ranges("DerivedNormalizationProps.txt", (a,b,property) => {
    if (property === "Full_Composition_Exclusion") for (let i=a; i<=b; i++) excluded.add(i)
})
ranges("EastAsianWidth.txt", (a,b,property) => {
    if (property === "W" || property === "F") props.fill(2,a,b+1)
})
for (const row of lines("UnicodeData.txt")) {
    const [code,,category,combining,,mapping] = row.split(";")
    const c = hex(code)
    const width = ["Mn","Me","Cc","Cf"].includes(category) ? 0 : props[c] || 1
    props[c] = width + 4 * Number(combining)
    if (!mapping) continue
    const compatible = mapping.startsWith("<")
    const points = mapping.replace(/^<[^>]+> /,"").split(" ").map(hex)
    props[c] += 1024 * (2 * decomposed.length + Number(compatible))
    decomposed.push(points.length,...points)
    if (points.length === 2 && !compatible && !excluded.has(c)) pairs.push([...points,c])
}
pairs.sort((a,b) => a[0]-b[0] || a[1]-b[1])
const changes: number[] = []
for (let i=0; i<count; i++) {
    if (i===0 || props[i] !== props[i-1]) changes.push(i,props[i])
}
function array(type: string, name: string, values: number[]) {
    const rows: string[] = []
    for (let i=0; i<values.length; i+=16) rows.push("    "+values.slice(i,i+16).join(", ")+",")
    return "static const "+type+" "+name+"[] = {\n"+rows.join("\n")+"\n};\n"
}
let output = array("int32_t","properties",changes) + array("int32_t","decomposition",decomposed)
output += array("int32_t","compositions",pairs.flat())

const times: number[] = []
const offsets: number[] = []
const tails = new Map<string,number[]>()
const zones = new Map<string,number[]>()
const names: string[] = []
const records: number[] = []
function seconds(text: string) {
    const [h,m=0,s=0] = text.replace(/^[+-]/,"").split(":").map(Number)
    return (text.startsWith("-") ? -1 : 1)*(h*3600+m*60+s)
}
function transition(year: number, rule: string, offset: number) {
    const [date,time="2"] = rule.split("/")
    if (!/^M\d+\.\d\.\d$/.test(date)) throw Error(rule)
    const [month,week,day] = date.slice(1).split(".").map(Number)
    const first = new Date(Date.UTC(year,month-1,1)).getUTCDay()
    let d = 1 + (day-first+7)%7 + (week-1)*7
    if (d > new Date(Date.UTC(year,month,0)).getUTCDate()) d -= 7
    return Date.UTC(year,month-1,d)/1000 + seconds(time) - offset
}
function future(footer: string) {
    const [names,start,end] = footer.split(",")
    if (!start) return [0,0]
    if (tails.has(footer)) return tails.get(footer)!
    const match = /^(?:<[^>]+>|[A-Za-z]+)([-+:0-9]+)(?:<[^>]+>|[A-Za-z]+)([-+:0-9]*)$/.exec(names)
    if (!match) throw Error(footer)
    const normal = -seconds(match[1])
    const summer = match[2] ? -seconds(match[2]) : normal+3600
    const rows: number[][] = []
    for (let y=1999; y<=2400; y++) {
        rows.push([transition(y,start,normal),summer],[transition(y,end,summer),normal])
    }
    const first = times.length
    for (const [t,offset] of rows.sort((a,b) => a[0]-b[0])) {
        times.push(t)
        offsets.push(offset)
    }
    const result = [first,times.length]
    tails.set(footer,result)
    return result
}
for (const name of lines("tzdata/zones").sort()) {
    const data = readFileSync(root+"tzdata/zoneinfo/"+name)
    const key = data.toString("base64")
    if (!zones.has(key)) {
        const n = (at: number) => data.readUInt32BE(at)
        const base = 44+n(20)+n(24)+8*n(28)+5*n(32)+6*n(36)+n(40)
        if (data.toString("ascii",base,base+4) !== "TZif") throw Error(name)
        const total = n(base+32)
        const at = base+44
        const types = at+total*9
        const initial = data.readInt32BE(types)
        const first = times.length
        for (let i=0; i<total; i++) {
            const stamp = Number(data.readBigInt64BE(at+8*i))
            if (!Number.isSafeInteger(stamp)) throw Error(name)
            times.push(stamp)
            offsets.push(data.readInt32BE(types+data[at+total*8+i]*6))
        }
        const footer = data.toString("ascii",data.lastIndexOf(10,data.length-2)+1,data.length-1)
        zones.set(key,[first,times.length,initial,...future(footer)])
    }
    names.push(JSON.stringify(name))
    records.push(...zones.get(key)!)
}
output += "static const char *const zone_names[] = {\n    "+names.join(",\n    ")+"\n};\n"
output += array("int32_t","zone_records",records)+array("int64_t","transitions",times)+array("int32_t","offsets",offsets)
writeFileSync("std/text_data.h",output)
