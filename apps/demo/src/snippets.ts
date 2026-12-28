import type { RenderOptions } from 'pdf-template-editor/generate'

// The code that makes the same PDFs as the Generate page. The shared tests in "parity" run it in each language.

export const languages = { JavaScript: javascript, Java: java, Python: python, 'C#': csharp, Go: go }
export type Language = keyof typeof languages

type Part = string | false | undefined

/** One line for each option that somebody chose. */
const chosen = (indent: string, ...parts: Part[]) => parts.filter((part) => !!part).map((part) => `\n${indent}${part}`)

/** Turns a name such as `fill-in` or `PDF/A-3a` into `FillIn` or `PDFA3a`. */
const joined = (name: string) => name.replace(/(^|[^\w])(\w)/g, (_, __, letter: string) => letter.toUpperCase())

function javascript(name: string, options: RenderOptions): string {
  const list = (names: readonly string[]) => `[${names.map((name) => `'${name}'`).join(', ')}]`
  const lines = chosen(
    '  ',
    options.version && `version: '${options.version}',`,
    options.standards && `standards: ${list(options.standards)},`,
    options.date && `date: new Date('${second(options.date)}'),`,
    options.includeTemplate && 'includeTemplate: true,',
    options.attachments && "attachments: [{ name: 'data.json', content: data, relationship: 'data' }],",
    options.password !== undefined && 'password: process.env.PDF_PASSWORD,',
    options.permissions && `permissions: ${list(options.permissions)},`,
  )
  return `import { readFile, writeFile } from 'node:fs/promises'
import { loadTemplate } from 'pdf-template-editor/generate'

const template = await loadTemplate(await readFile('${name}.pdftemplate'))
const data = await readFile('${name}.json', 'utf8')
const pdf = await template.render(data${lines.length > 0 ? `, {${lines.join('')}\n}` : ''})
await writeFile('${name}.pdf', pdf)
`
}

function java(name: string, options: RenderOptions): string {
  /** Such as `Standard.PDF_A_3A` for `PDF/A-3a`. */
  const list = (kind: string, names: readonly string[]) =>
    names.map((name) => `${kind}.${name.toUpperCase().replace(/[^A-Z\d]/g, '_')}`).join(', ')
  const attachment = 'Attachment.of("data.json", data.getBytes(StandardCharsets.UTF_8))'
  const lines = chosen(
    '    ',
    options.version && `.withVersion(${list('RenderOptions.Version', [`PDF ${options.version}`])})`,
    options.standards && `.withStandards(${list('Standard', options.standards)})`,
    options.date && `.withDate(Instant.parse("${second(options.date)}"))`,
    options.includeTemplate && '.withIncludeTemplate(true)',
    options.attachments && `.withAttachments(${attachment}\n        .withRelationship(Attachment.Relationship.DATA))`,
    options.password !== undefined && '.withPassword(System.getenv("PDF_PASSWORD"))',
    options.permissions && `.withPermissions(${list('Permission', options.permissions)})`,
  )
  const imports = chosen(
    'import ',
    'io.github.charithdk.pdftemplate.*;',
    options.attachments && 'java.nio.charset.StandardCharsets;',
    'java.nio.file.Files;',
    'java.nio.file.Path;',
    options.date && 'java.time.Instant;',
  )
  return `${imports.join('').trimStart()}

PdfTemplate template = PdfTemplate.load(Path.of("${name}.pdftemplate"));
String data = Files.readString(Path.of("${name}.json"));
${lines.length > 0 ? `RenderOptions options = RenderOptions.defaults()${lines.join('')};\n` : ''}byte[] pdf = template.render(data${lines.length > 0 ? ', options' : ''});
Files.write(Path.of("${name}.pdf"), pdf);
`
}

function python(name: string, options: RenderOptions): string {
  const list = (names: readonly string[]) => `[${names.map((name) => `"${name}"`).join(', ')}]`
  const lines = chosen(
    '    ',
    options.version && `version="${options.version}",`,
    options.standards && `standards=${list(options.standards)},`,
    options.date && `date=datetime(${numbers(options.date).join(', ')}, tzinfo=timezone.utc),`,
    options.includeTemplate && 'include_template=True,',
    options.attachments && 'attachments=[Attachment("data.json", data, relationship="data")],',
    options.password !== undefined && 'password=os.environ["PDF_PASSWORD"],',
    options.permissions && `permissions=${list(options.permissions)},`,
  )
  const imports = chosen(
    '',
    options.password !== undefined && 'import os',
    options.date && 'from datetime import datetime, timezone',
    'from pathlib import Path',
  )
  return `${imports.join('').trimStart()}

from pdf_template_engine import ${options.attachments ? 'Attachment, ' : ''}PdfTemplate

template = PdfTemplate.load("${name}.pdftemplate")
data = Path("${name}.json").read_bytes()
pdf = template.render(${lines.length > 0 ? `\n    data,${lines.join('')}\n` : 'data'})
Path("${name}.pdf").write_bytes(pdf)
`
}

function csharp(name: string, options: RenderOptions): string {
  const list = (kind: string, names: readonly string[]) =>
    `[${names.map((name) => `${kind}.${joined(name).replace('PDF', 'Pdf')}`).join(', ')}]`
  const lines = chosen(
    '    ',
    options.version && `Version = PdfVersion.Pdf${options.version.replace('.', '')},`,
    options.standards && `Standards = ${list('Standard', options.standards)},`,
    options.date && `Date = new DateTimeOffset(${numbers(options.date).join(', ')}, TimeSpan.Zero),`,
    options.includeTemplate && 'IncludeTemplate = true,',
    options.attachments && 'Attachments = [new Attachment("data.json", data) { Relationship = Relationship.Data }],',
    options.password !== undefined && 'Password = Environment.GetEnvironmentVariable("PDF_PASSWORD")!,',
    options.permissions && `Permissions = ${list('Permission', options.permissions)},`,
  )
  return `using PdfTemplateEngine;

var template = PdfTemplate.Load("${name}.pdftemplate");
var data = File.ReadAllBytes("${name}.json");
var pdf = template.Render(data${lines.length > 0 ? `, new RenderOptions\n{${lines.join('')}\n}` : ''});
File.WriteAllBytes("${name}.pdf", pdf);
`
}

function go(name: string, options: RenderOptions): string {
  const list = (names: readonly string[]) => names.map((name) => `pdftemplate.${joined(name)}`).join(', ')
  const attachment = 'pdftemplate.Attachment{Name: "data.json", Content: data, Relationship: pdftemplate.Data}'
  const lines = chosen(
    '\t\t',
    options.version && `pdftemplate.WithVersion(pdftemplate.PDF${options.version.replace('.', '')}),`,
    options.standards && `pdftemplate.WithStandards(${list(options.standards)}),`,
    options.date && `pdftemplate.WithDate(time.Date(${numbers(options.date).join(', ')}, 0, time.UTC)),`,
    options.includeTemplate && 'pdftemplate.WithTemplateFile(),',
    options.attachments && `pdftemplate.WithAttachments(${attachment}),`,
    options.password !== undefined && 'pdftemplate.WithPassword(os.Getenv("PDF_PASSWORD")),',
    options.permissions && `pdftemplate.WithPermissions(${list(options.permissions)}),`,
  )
  return `package main

import (
	"log"
	"os"
${options.date ? '\t"time"\n' : ''}
	"github.com/charithdk/pdf-template-editor/go/pdftemplate"
)

func main() {
	template, err := pdftemplate.LoadFile("${name}.pdftemplate")
	if err != nil {
		log.Fatal(err)
	}
	data, err := os.ReadFile("${name}.json")
	if err != nil {
		log.Fatal(err)
	}
	pdf, err := template.Render(data${lines.length > 0 ? `,${lines.join('')}\n\t` : ''})
	if err != nil {
		log.Fatal(err)
	}
	if err := os.WriteFile("${name}.pdf", pdf, 0o644); err != nil {
		log.Fatal(err)
	}
}
`
}

/** PDFs don't keep fractions of a second. */
const second = (date: Date) => date.toISOString().replace(/\.\d+/, '')

/** The year, month, day, hour, minute and second in UTC. */
const numbers = (date: Date) => second(date).match(/\d+/g)!.map(Number)
