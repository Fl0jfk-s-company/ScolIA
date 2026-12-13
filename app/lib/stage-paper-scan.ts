/**
 * Documents signés sur papier : mise en PDF (photos comprises), allègement des scans
 * trop lourds, et ajout à la suite de la convention.
 */
import path from "node:path";
import { createRequire } from "node:module";
import { PDFBool, PDFDocument, PDFName, StandardFonts, rgb, type PDFPage } from "pdf-lib";

export const PAPER_MAX_INPUT_BYTES = 25 * 1024 * 1024;
const MAX_PAGES = 30;
/** Au-delà, le PDF est repassé en images compressées. */
const HEAVY_PDF_BYTES = 3 * 1024 * 1024;
/** Plus grand côté d'une page compressée : environ 150 ppp en A4, signature lisible. */
const MAX_PIXELS = 1754;
const JPEG_QUALITY = 78;

/** Marque les pages ajoutées, pour ne jamais dessiner de paraphe dessus. */
const PAPER_PAGE_MARK = PDFName.of("ScoliaPaperCopy");

export function isPaperCopyPage(page: PDFPage): boolean {
  return page.node.has(PAPER_PAGE_MARK);
}

export type PaperKind = "pdf" | "jpg" | "png";

export function paperKind(bytes: Uint8Array): PaperKind | null {
  if (bytes[0] === 0x25 && bytes[1] === 0x50 && bytes[2] === 0x44 && bytes[3] === 0x46) return "pdf";
  if (bytes[0] === 0xff && bytes[1] === 0xd8) return "jpg";
  if (bytes[0] === 0x89 && bytes[1] === 0x50 && bytes[2] === 0x4e && bytes[3] === 0x47) return "png";
  return null;
}

async function shrinkImage(bytes: Buffer): Promise<{ jpg: Buffer; width: number; height: number }> {
  const { createCanvas, loadImage } = await import("@napi-rs/canvas");
  const image = await loadImage(bytes);
  const scale = Math.min(1, MAX_PIXELS / Math.max(image.width, image.height));
  const width = Math.max(1, Math.round(image.width * scale));
  const height = Math.max(1, Math.round(image.height * scale));
  const canvas = createCanvas(width, height);
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#ffffff";
  ctx.fillRect(0, 0, width, height);
  ctx.drawImage(image, 0, 0, width, height);
  return { jpg: canvas.toBuffer("image/jpeg", JPEG_QUALITY), width, height };
}

async function addImagePage(doc: PDFDocument, bytes: Buffer): Promise<void> {
  const { jpg, width, height } = await shrinkImage(bytes);
  const landscape = width > height;
  const pageW = landscape ? 841.89 : 595.28;
  const pageH = landscape ? 595.28 : 841.89;
  const page = doc.addPage([pageW, pageH]);
  const embedded = await doc.embedJpg(jpg);
  const scale = Math.min((pageW - 24) / width, (pageH - 24) / height);
  page.drawImage(embedded, {
    x: (pageW - width * scale) / 2,
    y: (pageH - height * scale) / 2,
    width: width * scale,
    height: height * scale,
  });
}

async function rasterizePdf(bytes: Uint8Array): Promise<Uint8Array> {
  const { getDocument } = await import("pdfjs-dist/legacy/build/pdf.mjs");
  const { createCanvas } = await import("@napi-rs/canvas");
  const require = createRequire(__filename);
  // pdf.js exige des « / », y compris sous Windows.
  const fonts = `${path
    .join(path.dirname(require.resolve("pdfjs-dist/package.json")), "standard_fonts")
    .split(path.sep)
    .join("/")}/`;
  const task = getDocument({
    // pdf.js détache le tampon reçu : on lui donne une copie.
    data: new Uint8Array(bytes),
    useWorkerFetch: false,
    useSystemFonts: true,
    standardFontDataUrl: fonts,
  });
  const source = await task.promise;
  try {
    const out = await PDFDocument.create();
    for (let n = 1; n <= source.numPages; n++) {
      const page = await source.getPage(n);
      const base = page.getViewport({ scale: 1 });
      const viewport = page.getViewport({
        scale: Math.min(2.2, MAX_PIXELS / Math.max(base.width, base.height)),
      });
      const canvas = createCanvas(Math.ceil(viewport.width), Math.ceil(viewport.height));
      const context = canvas.getContext("2d");
      await page.render({
        canvasContext: context as unknown as CanvasRenderingContext2D,
        viewport,
        canvas: canvas as unknown as HTMLCanvasElement,
      }).promise;
      const img = await out.embedJpg(canvas.toBuffer("image/jpeg", JPEG_QUALITY));
      const target = out.addPage([base.width, base.height]);
      target.drawImage(img, { x: 0, y: 0, width: base.width, height: base.height });
    }
    return out.save();
  } finally {
    await task.destroy();
  }
}

/** JPEG 2000 et JBIG2 : sans leurs décodeurs, le rendu donnerait des pages blanches. */
function usesFragileImageFormat(pdf: Uint8Array): boolean {
  const raw = Buffer.from(pdf).toString("latin1");
  return raw.includes("JPXDecode") || raw.includes("JBIG2Decode");
}

/** Assemble les fichiers reçus (PDF et/ou photos) en un seul PDF raisonnablement léger. */
export async function buildPaperScanPdf(
  files: Buffer[],
): Promise<{ ok: true; pdf: Uint8Array } | { ok: false; error: string }> {
  if (!files.length) return { ok: false, error: "Aucun fichier reçu." };
  if (files.reduce((sum, f) => sum + f.length, 0) > PAPER_MAX_INPUT_BYTES) {
    return { ok: false, error: "Fichier trop lourd (25 Mo maximum)." };
  }
  if (files.some((f) => !paperKind(f))) {
    return { ok: false, error: "Fichier non accepté : PDF, JPG ou PNG uniquement." };
  }
  try {
    const doc = await PDFDocument.create();
    for (const file of files) {
      if (paperKind(file) === "pdf") {
        const source = await PDFDocument.load(file);
        if (doc.getPageCount() + source.getPageCount() > MAX_PAGES) {
          return { ok: false, error: `Document trop long (${MAX_PAGES} pages maximum).` };
        }
        for (const page of await doc.copyPages(source, source.getPageIndices())) doc.addPage(page);
      } else {
        await addImagePage(doc, file);
      }
    }
    if (doc.getPageCount() > MAX_PAGES) {
      return { ok: false, error: `Document trop long (${MAX_PAGES} pages maximum).` };
    }
    let pdf = await doc.save();
    // Les champs remplis ou signatures dessinées dans un lecteur PDF vivent dans des
    // annotations : on ne repasse en images que les documents réellement lourds.
    if (pdf.length > HEAVY_PDF_BYTES && !usesFragileImageFormat(pdf)) {
      try {
        const lighter = await rasterizePdf(pdf);
        if (lighter.length < pdf.length) pdf = lighter;
      } catch (err) {
        console.warn("[stages] compression du scan impossible, original conservé:", err);
      }
    }
    return { ok: true, pdf };
  } catch (err) {
    console.warn("[stages] scan illisible:", err);
    return {
      ok: false,
      error: "Ce document ne peut pas être ouvert (protégé ou abîmé). Envoyez-le à nouveau.",
    };
  }
}

/** Ajoute des exemplaires signés à la fin du PDF, avec un bandeau sur chaque page. */
export async function appendPaperCopies(
  basePdf: Uint8Array,
  copies: Array<{ pdf: Uint8Array; title: string }>,
): Promise<Uint8Array> {
  if (!copies.length) return basePdf;
  const doc = await PDFDocument.load(basePdf);
  const bold = await doc.embedFont(StandardFonts.HelveticaBold);
  for (const copy of copies) {
    const source = await PDFDocument.load(copy.pdf);
    const pages = await doc.copyPages(source, source.getPageIndices());
    pages.forEach((page, index) => {
      doc.addPage(page);
      page.node.set(PAPER_PAGE_MARK, PDFBool.True);
      const { width, height } = page.getSize();
      const label = `${copy.title} — page ${index + 1}/${pages.length}`.replace(/[^\x20-\xFF]/g, "-");
      page.drawRectangle({ x: 0, y: height - 14, width, height: 14, color: rgb(1, 1, 1) });
      page.drawText(label, { x: 8, y: height - 10, size: 7, font: bold, color: rgb(0.12, 0.24, 0.17) });
    });
  }
  return doc.save();
}

/** Retire les pages ajoutées ; rend le tampon d'origine s'il n'y en avait aucune. */
export async function removePaperCopies(pdf: Uint8Array): Promise<Uint8Array> {
  const doc = await PDFDocument.load(pdf);
  const pages = doc.getPages();
  if (!pages.some(isPaperCopyPage)) return pdf;
  for (let i = pages.length - 1; i >= 0; i--) {
    if (isPaperCopyPage(pages[i]!)) doc.removePage(i);
  }
  return doc.save();
}

/** Référence de version imprimée en bas de chaque page du PDF envoyé par e-mail. */
export async function stampVersionReference(pdf: Uint8Array, reference: string): Promise<Uint8Array> {
  const doc = await PDFDocument.load(pdf);
  const font = await doc.embedFont(StandardFonts.Helvetica);
  for (const page of doc.getPages()) {
    page.drawText(reference, { x: 8, y: 5, size: 6.5, font, color: rgb(0.35, 0.38, 0.4) });
  }
  return doc.save();
}
