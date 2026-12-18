#!/usr/bin/env node
import {readFile, writeFile} from "node:fs/promises"
import {buffer} from "node:stream/consumers"
import {gzipSync, gunzipSync} from "node:zlib"
import {createPatch, applyPatch} from "diff"
import {zipSync, unzipSync} from "fflate"
import tar from "tar-stream"
import PostalMime from "postal-mime"
import plist from "plist"
import {PDFContentStream, PDFDocument, PDFRawStream, decodePDFRawStream, rgb} from "pdf-lib"
import {chromium} from "playwright-core"

type Box = {page:number, x:number, y:number, width:number, height:number}
type Edit = {source:string, output:string, swaps:Record<string,string>, boxes:Box[]}
type Files = Record<string,number[]>

function safeName(name:string) {
    if (!name || name.startsWith("/") || name.includes("\\") || name.includes("\0") ||
        name.split("/").includes("..") || /^[a-z]:/i.test(name) || name === "__proto__")
        throw Error("unsafe archive entry")
    return name
}

async function pack(kind:string, files:Files) {
    const entries = Object.entries(files).map(([key,data]) => [safeName(key), Buffer.from(data)] as const)
    if (kind === "zip") return zipSync(Object.fromEntries(entries))
    if (kind !== "tar" && kind !== "tar.gz") throw Error("unknown archive format")
    const stream = tar.pack()
    const result = buffer(stream)
    for (const [name,data] of entries) stream.entry({name},data)
    stream.finalize()
    return kind === "tar" ? await result : gzipSync(await result)
}

async function unpack(kind:string, bytes:Buffer) {
    const result:Files = Object.create(null)
    let size = 0
    function reserve(name:string, length:number) {
        size += length
        if (size > 64*1024*1024 || Object.hasOwn(result,safeName(name))) throw Error("large or duplicate entry")
    }
    if (kind === "zip") {
        const files = unzipSync(bytes,{filter: entry => {
            reserve(entry.name,entry.originalSize)
            if (entry.name.endsWith("/")) return false
            result[entry.name] = []
            return true
        }})
        for (const [name,data] of Object.entries(files)) result[name] = Array.from(data)
    } else {
        if (kind !== "tar" && kind !== "tar.gz") throw Error("unknown archive format")
        const stream = tar.extract()
        stream.end(kind === "tar" ? bytes : gunzipSync(bytes,{maxOutputLength:72*1024*1024}))
        for await (const entry of stream) {
            if (entry.header.type === "directory") { await buffer(entry); continue }
            if (entry.header.type !== "file") throw Error("expected regular file")
            reserve(entry.header.name,entry.header.size)
            result[entry.header.name] = Array.from(await buffer(entry))
        }
    }
    return result
}

async function edit(options:Edit) {
    const document = await PDFDocument.load(await readFile(options.source))
    const utf16 = (text:string) => Buffer.from(text,"utf16le").swap16().toString("latin1")
    for (const page of document.getPages()) {
        if (!Object.keys(options.swaps).length) break
        const streams = page.node.normalizedEntries().Contents
        for (let i=0; i<streams.size(); i++) {
            const stream = streams.lookup(i)
            if (stream instanceof PDFContentStream) continue
            if (!(stream instanceof PDFRawStream)) throw Error("invalid page stream")
            const content = Buffer.from(decodePDFRawStream(stream).decode()).toString("latin1")
            let changed = content
            for (const [before,after] of Object.entries(options.swaps)) {
                if (!before) throw Error("empty search string")
                changed = changed.replaceAll(utf16(before),()=>utf16(after))
            }
            if (content !== changed) streams.set(i,document.context.register(
                document.context.flateStream(Buffer.from(changed,"latin1"))))
        }
    }
    for (const {page,...box} of options.boxes) {
        document.getPage(page-1).drawRectangle({...box,color:rgb(1,1,1)})
    }
    await writeFile(options.output,await document.save())
}

async function run(command:string, input:string) {
    const data = JSON.parse(input)
    switch (command) {
        case "pack": return writeFile(data.output,await pack(data.kind,data.files))
        case "unpack": return unpack(data.kind,await readFile(data.source))
        case "gzip": return writeFile(data.output,gzipSync(await readFile(data.source)))
        case "gunzip": return writeFile(data.output,gunzipSync(await readFile(data.source),{maxOutputLength:67108864}))
        case "diff": return createPatch(data.name,data.before,data.after)
        case "patch": {
            const result = applyPatch(data.before,data.patch)
            if (result === false) throw Error("patch does not apply")
            return result
        }
        case "plist.write": return plist.build(data)
        case "plist.read": return plist.parse(data)
        case "mail": {
            const message = await PostalMime.parse(await readFile(data))
            return {subject:message.subject ?? "", sender:message.from?.address ?? "",
                text:message.text ?? "", html:message.html ?? "", headers:message.headers.map(({key,value})=>({key,value})),
                attachments:message.attachments.map(item=>({name:item.filename ?? "", mime:item.mimeType,
                    cid:item.contentId ?? "", bytes:Array.from(new Uint8Array(item.content))}))}
        }
        case "pdf.pages": return (await PDFDocument.load(await readFile(data))).getPageCount()
        case "pdf.edit": return edit(data)
        case "pdf.create": {
            const document = await PDFDocument.create()
            document.addPage().drawText(data.text,{x:40,y:760,size:12})
            return writeFile(data.output,await document.save())
        }
        case "html": {
            const browser = await chromium.launch({executablePath:process.env.HILEN_CHROMIUM,headless:true})
            try {
                const page = await browser.newPage({javaScriptEnabled:false,serviceWorkers:"block"})
                await page.route("**/*",route=>route.abort())
                const style = String(data.css).replace(/<\/style/gi,"<\\/style")
                await page.setContent(`<style>${style}</style>${data.html}`,{timeout:15000})
                if (data.image) await page.screenshot({path:data.output,type:"png",fullPage:true})
                else await page.pdf({path:data.output,printBackground:true,preferCSSPageSize:true})
            } finally { await browser.close() }
            return
        }
        default: throw Error("unknown operation")
    }
}

try {
    const value = await run(process.argv[2],await readFile(process.argv[3],"utf8"))
    process.stdout.write(JSON.stringify(value ?? null))
} catch (error) {
    console.error(error instanceof Error ? error.message : "format error")
    process.exitCode = 1
}
