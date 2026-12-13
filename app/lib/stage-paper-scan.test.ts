import { test } from "node:test";
import assert from "node:assert/strict";
import { randomFillSync } from "node:crypto";
import { createCanvas } from "@napi-rs/canvas";
import { PDFDocument } from "pdf-lib";
import {
  appendPaperCopies,
  buildPaperScanPdf,
  isPaperCopyPage,
  removePaperCopies,
  stampVersionReference,
} from "./stage-paper-scan";
import { selectSignedDocumentAttachments } from "./stage-reply-attachments";

async function pdfWithPages(n: number): Promise<Buffer> {
  const doc = await PDFDocument.create();
  for (let i = 0; i < n; i++) doc.addPage([595, 842]).drawText(`page ${i + 1}`, { x: 50, y: 700 });
  return Buffer.from(await doc.save());
}

function noisyPhoto(width: number, height: number): Buffer {
  const canvas = createCanvas(width, height);
  const ctx = canvas.getContext("2d");
  const img = ctx.createImageData(width, height);
  randomFillSync(img.data);
  for (let i = 3; i < img.data.length; i += 4) img.data[i] = 255;
  ctx.putImageData(img, 0, 0);
  return canvas.toBuffer("image/png");
}

test("assemble PDF et photos, une page par photo", async () => {
  const result = await buildPaperScanPdf([await pdfWithPages(2), noisyPhoto(900, 1200)]);
  assert.ok(result.ok);
  assert.equal((await PDFDocument.load(result.pdf)).getPageCount(), 3);
});

test("allège une grande photo", async () => {
  const photo = noisyPhoto(2000, 2600);
  const result = await buildPaperScanPdf([photo]);
  assert.ok(result.ok);
  assert.ok(result.pdf.length < photo.length);
});

test("repasse en images un PDF lourd sans perdre de page", async () => {
  const doc = await PDFDocument.create();
  for (let i = 0; i < 2; i++) {
    const image = await doc.embedPng(noisyPhoto(1200, 1600));
    doc.addPage([595, 842]).drawImage(image, { x: 0, y: 0, width: 595, height: 842 });
  }
  const heavy = Buffer.from(await doc.save());
  const result = await buildPaperScanPdf([heavy]);
  assert.ok(result.ok);
  assert.equal((await PDFDocument.load(result.pdf)).getPageCount(), 2);
  assert.ok(result.pdf.length < heavy.length / 2, `${result.pdf.length} >= ${heavy.length} / 2`);
});

test("refuse un fichier d'un autre type, un PDF abîmé ou trop long", async () => {
  assert.equal((await buildPaperScanPdf([Buffer.from("bonjour")])).ok, false);
  assert.equal((await buildPaperScanPdf([Buffer.from("%PDF-abime")])).ok, false);
  assert.equal((await buildPaperScanPdf([await pdfWithPages(31)])).ok, false);
});

test("les exemplaires ajoutés sont marqués, retirables, et survivent à un réenregistrement", async () => {
  const base = await pdfWithPages(3);
  const merged = await appendPaperCopies(base, [{ pdf: await pdfWithPages(2), title: "Exemplaire — tuteur" }]);
  const resaved = await (await PDFDocument.load(merged)).save();
  const pages = (await PDFDocument.load(resaved)).getPages();
  assert.deepEqual(pages.map(isPaperCopyPage), [false, false, false, true, true]);
  assert.equal((await PDFDocument.load(await removePaperCopies(resaved))).getPageCount(), 3);
  assert.equal((await PDFDocument.load(await stampVersionReference(base, "Réf. STG-abc"))).getPageCount(), 3);
});

test("garde les PDF et les grandes photos, jamais les logos de signature d'e-mail", () => {
  const pdf = { content: Buffer.from("%PDF-1.7") };
  const jpg = (size: number) => ({ content: Buffer.concat([Buffer.from([0xff, 0xd8]), Buffer.alloc(size)]) });
  const logo = jpg(4_000);
  const photo = jpg(200_000);
  assert.deepEqual(selectSignedDocumentAttachments([logo, pdf, photo]), [pdf, photo]);
  assert.deepEqual(selectSignedDocumentAttachments([logo, photo]), [photo]);
  assert.deepEqual(selectSignedDocumentAttachments([logo]), []);
});
