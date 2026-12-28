import { loadTemplate } from 'pdf-template-editor/generate'

/** Makes a PDF on the server, from the template file that was sent. */
export async function POST(request: Request) {
  const template = await loadTemplate(await request.blob())
  const pdf = await template.render(template.sample, { date: new Date('2026-12-23T10:00:00Z') })
  return new Response(pdf, { headers: { 'content-type': 'application/pdf' } })
}
