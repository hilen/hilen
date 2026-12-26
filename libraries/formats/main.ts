#!/usr/bin/env node
import {mkdtemp, readFile, rm, writeFile} from "node:fs/promises"
import {existsSync} from "node:fs"
import {tmpdir} from "node:os"
import {join} from "node:path"
import {buffer} from "node:stream/consumers"
import {gzipSync, gunzipSync} from "node:zlib"
import {createPatch, applyPatch} from "diff"
import {zipSync, unzipSync} from "fflate"
import tar from "tar-stream"
import PostalMime, {type Attachment, type Header} from "postal-mime"
import plist from "plist"
import {PDFContentStream, PDFDict, PDFDocument, PDFName, PDFRawStream, decodePDFRawStream, rgb} from "pdf-lib"
import {chromium} from "playwright-core"
import fontPath from "./node_modules/dejavu-fonts-ttf/ttf/DejaVuSans.ttf"

type Box = {page:number, x:number, y:number, width:number, height:number}
type Edit = {source:string, output:string, swaps:Record<string,string>, boxes:Box[]}
type Files = Record<string,number[]>
type Resource = {content_type:string, bytes:number[]}
type Render = {
    html:string
    css:string
    output:string
    image:boolean
    options?: {screen?:boolean, resources?:Record<string,Resource>, base_url?:string}
}

type MailPart = {
    headers:Header[]
    contentType:{parsed:{value:string}}
    childNodes:MailPart[]
}

type ParsedMail = PostalMime & {
    root:MailPart
    isInlineTextNode(node:MailPart):boolean
}

function contentLocation(part:MailPart) {
    return part.headers.find(header => header.key === "content-location")?.value.trim() ?? ""
}

function mailBodyLocations(parser:ParsedMail) {
    const locations = new Map<string,string>()
    const visit = (part:MailPart) => {
        const type = part.contentType.parsed.value
        if (parser.isInlineTextNode(part) && !locations.has(type))
            locations.set(type, contentLocation(part))
        for (const child of part.childNodes) visit(child)
    }
    visit(parser.root)
    return {html_location:locations.get("text/html") ?? "", text_location:locations.get("text/plain") ?? ""}
}

type MailPartCollector = PostalMime & {
    attachments:Attachment[]
    collectAttachment(node:MailPart, content:ArrayBuffer, related:boolean, depthExceeded:boolean):void
}

class MailWithLocations extends PostalMime {
    readonly locations = new WeakMap<Attachment,string>()

    collectAttachment(node:MailPart, content:ArrayBuffer, related:boolean, depthExceeded:boolean) {
        // PostalMime does not expose MIME part headers on its attachments.
        const collector = PostalMime.prototype as MailPartCollector
        collector.collectAttachment.call(this, node, content, related, depthExceeded)
        const attachments = (this as unknown as MailPartCollector).attachments
        this.locations.set(attachments[attachments.length - 1], contentLocation(node))
    }
}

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
        const {Contents:streams, Font:fonts} = page.node.normalizedEntries()
        const winAnsi = new Set(fonts.keys().filter(key => {
            const font = fonts.lookup(key)
            return font instanceof PDFDict && String(font.lookup(PDFName.of("Encoding"))) === "/WinAnsiEncoding"
        }).map(key => key.toString()))
        for (let i=0; i<streams.size(); i++) {
            const stream = streams.lookup(i)
            if (stream instanceof PDFContentStream) continue
            if (!(stream instanceof PDFRawStream)) throw Error("invalid page stream")
            const content = Buffer.from(decodePDFRawStream(stream).decode()).toString("latin1")
            let changed = content
            let simple = false
            changed = changed.replace(/(\/[^\s/]+)\s+[-.\d]+\s+Tf|<([\da-f]+)>\s+Tj/gi,(token,font,hex) => {
                if (font) {
                    simple = winAnsi.has(font)
                    return token
                }
                if (!simple || hex.length % 2) return token
                let text = Buffer.from(hex,"hex").toString("latin1")
                for (const [before,after] of Object.entries(options.swaps)) {
                    if (!before || /[^\x20-\x7e]/.test(before)) continue
                    if (text.includes(before) && /[^\x20-\x7e]/.test(after)) throw Error("unsupported font encoding for replacement")
                    text = text.replaceAll(before,()=>after)
                }
                return "<"+Buffer.from(text,"latin1").toString("hex")+"> Tj"
            })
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

async function render(data:Render) {
    let folder: string | undefined
    try {
        const env = {...process.env}
        if (process.platform === "linux" && !env.FONTCONFIG_FILE && !existsSync("/etc/fonts/fonts.conf")) {
            folder = await mkdtemp(join(tmpdir(),"hilen-fonts-"))
            const font = fontPath.startsWith("data:") ? Buffer.from(fontPath.split(",")[1],"base64") : await readFile(fontPath)
            await writeFile(join(folder,"DejaVuSans.ttf"),font)
            env.FONTCONFIG_FILE = join(folder,"fonts.conf")
            await writeFile(env.FONTCONFIG_FILE,'<fontconfig><dir prefix="relative">.</dir><cachedir prefix="relative">.</cachedir></fontconfig>')
        }
        const browser = await chromium.launch({executablePath:process.env.HILEN_CHROMIUM,headless:true,env})
        try {
            await renderPage(browser,data)
        } finally { await browser.close() }
    } finally {
        if (folder) await rm(folder,{recursive:true,force:true})
    }
}

async function renderPage(browser:Awaited<ReturnType<typeof chromium.launch>>, data:Render) {
    const page = await browser.newPage({javaScriptEnabled:false,serviceWorkers:"block"})
    const base = new URL(data.options?.base_url || "https://hilen.invalid/")
    if (base.protocol !== "http:" && base.protocol !== "https:")
        throw Error("unsupported render base URL")
    const resources = new Map<string,{contentType:string, body:Buffer}>()
    const embedded: Record<string,string> = Object.create(null)
    for (const [key, resource] of Object.entries(data.options?.resources ?? {})) {
        const url = new URL(key, base)
        url.hash = ""
        const body = Buffer.from(resource.bytes)
        const contentType = resource.content_type
        if (url.protocol === "cid:") {
            if (!/^[\w.+-]+\/[\w.+-]+$/.test(contentType)) throw Error("invalid embedded resource media type")
            embedded[decodeURIComponent(url.href)] = `data:${contentType};base64,${body.toString("base64")}`
        } else if (url.protocol === "http:" || url.protocol === "https:") {
            resources.set(url.href, {contentType, body})
        } else throw Error("unsupported render resource URL")
    }
    const missing = new Set<string>()
    await page.route("**/*",route => {
        const resource = resources.get(route.request().url())
        if (!resource) missing.add(route.request().url())
        return resource ? route.fulfill(resource) : route.abort()
    })
    if (data.options?.screen) await page.emulateMedia({media:"screen"})
    let html = data.html
    if (Object.keys(embedded).length) {
        html = await page.evaluate(({source, urls}) => {
            const doc = new DOMParser().parseFromString(source, "text/html")
            for (const node of doc.querySelectorAll("[src], [href], [poster], [background]")) {
                for (const name of ["src", "href", "poster", "background"]) {
                    const value = node.getAttribute(name)
                    if (!value?.startsWith("cid:")) continue
                    let key = value
                    try { key = decodeURIComponent(value) } catch {}
                    if (Object.hasOwn(urls, key)) node.setAttribute(name, urls[key])
                }
            }
            return (doc.doctype ? new XMLSerializer().serializeToString(doc.doctype) : "") + doc.documentElement.outerHTML
        }, {source:html, urls:embedded})
    }
    const style = String(data.css).replace(/<\/style/gi,"<\\/style")
    const baseHref = base.href.replaceAll("&", "&amp;").replaceAll('"', "&quot;")
    await page.setContent(`<base href="${baseHref}"><style>${style}</style>${html}`,{timeout:15000})
    await page.evaluate(async () => { await document.fonts.ready })
    if (missing.size) throw Error("missing render resource: "+[...missing][0])
    if (data.image) await page.screenshot({path:data.output,type:"png",fullPage:true})
    else await page.pdf({path:data.output,printBackground:true,preferCSSPageSize:true})
}

function plistValue(value:unknown): unknown {
    if (value === null || value === undefined) throw Error("unsupported property list value")
    if (Buffer.isBuffer(value)) return Array.from(value)
    if (value instanceof Date) return value.toISOString()
    if (Array.isArray(value)) return value.map(plistValue)
    if (typeof value === "object") {
        return Object.fromEntries(Object.entries(value).map(([key,item]) => [key,plistValue(item)]))
    }
    return value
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
        case "plist.write": return plist.build(plistValue(data))
        case "plist.read": return plistValue(plist.parse(data))
        case "mail": {
            const parser = new MailWithLocations()
            const message = await parser.parse(await readFile(data))
            return {subject:message.subject ?? "", sender:message.from?.address ?? "",
                ...mailBodyLocations(parser as unknown as ParsedMail),
                text:message.text ?? "", html:message.html ?? "", headers:message.headers.map(({key,value})=>({key,value})),
                attachments:message.attachments.map(item=>({name:item.filename ?? "", mime:item.mimeType,
                    cid:item.contentId ?? "", location:parser.locations.get(item) ?? "",
                    bytes:Array.from(new Uint8Array(item.content))}))}
        }
        case "pdf.pages": return (await PDFDocument.load(await readFile(data))).getPageCount()
        case "pdf.edit": return edit(data)
        case "pdf.create": {
            const document = await PDFDocument.create()
            document.addPage().drawText(data.text,{x:40,y:760,size:12})
            return writeFile(data.output,await document.save())
        }
        case "html": return render(data)
        default: throw Error("unknown operation")
    }
}

try {
    const value = await run(process.argv[2],process.argv[3] ? await readFile(process.argv[3],"utf8") : (await buffer(process.stdin)).toString("utf8"))
    process.stdout.write(JSON.stringify(value ?? null))
} catch (error) {
    console.error(error instanceof Error ? error.message : "format error")
    process.exitCode = 1
}
