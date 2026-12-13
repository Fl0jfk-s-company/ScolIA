/** Planches de QR codes par classe (généré dans le navigateur ; liens jamais conservés côté serveur). */
export type QrCard = { nom: string; prenom: string; classe: string; url: string };

const slug = (s: string) =>
  s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 50);

export async function exportQrSheetsPdf(title: string, cards: QrCard[]): Promise<void> {
  const [{ jsPDF }, QRCode] = await Promise.all([import("jspdf"), import("qrcode")]);
  const doc = new jsPDF({ unit: "mm", format: "a4", compress: true });
  const W = doc.internal.pageSize.getWidth();
  const cols = 2;
  const rows = 4;
  const margin = 10;
  const cellW = (W - margin * 2) / cols;
  const cellH = 68;
  const byClass = new Map<string, QrCard[]>();
  for (const c of cards) (byClass.get(c.classe || "—") ?? byClass.set(c.classe || "—", []).get(c.classe || "—")!).push(c);
  let first = true;
  for (const [classe, list] of [...byClass.entries()].sort(([a], [b]) => a.localeCompare(b, "fr", { numeric: true }))) {
    list.sort((a, b) => a.nom.localeCompare(b.nom, "fr") || a.prenom.localeCompare(b.prenom, "fr"));
    for (let i = 0; i < list.length; i++) {
      if (i % (cols * rows) === 0) {
        if (!first) doc.addPage();
        first = false;
        doc.setFont("helvetica", "bold");
        doc.setFontSize(11);
        doc.setTextColor(30, 41, 59);
        doc.text(`${title} — ${classe}`, margin, 8);
      }
      const k = i % (cols * rows);
      const x = margin + (k % cols) * cellW;
      const y = 14 + Math.floor(k / cols) * cellH;
      const c = list[i];
      doc.setDrawColor(203, 213, 225);
      doc.setLineDashPattern([1.5, 1.5], 0);
      doc.rect(x + 1, y, cellW - 2, cellH - 3);
      doc.setLineDashPattern([], 0);
      const png = await QRCode.toDataURL(c.url, { errorCorrectionLevel: "M", margin: 1, width: 360 });
      doc.addImage(png, "PNG", x + 4, y + 4, 40, 40);
      doc.setFont("helvetica", "bold");
      doc.setFontSize(12);
      doc.setTextColor(15, 23, 42);
      const name = doc.splitTextToSize(`${c.prenom} ${c.nom.toUpperCase()}`, cellW - 52);
      doc.text(name, x + 48, y + 12);
      doc.setFont("helvetica", "normal");
      doc.setFontSize(9);
      doc.setTextColor(71, 85, 105);
      doc.text(c.classe, x + 48, y + 12 + name.length * 5 + 2);
      doc.text(doc.splitTextToSize("Scanne ce QR code avec ton téléphone pour choisir tes spécialités.", cellW - 52), x + 48, y + 30);
      doc.setFontSize(7);
      doc.setTextColor(148, 163, 184);
      doc.text("Personnel : ne le partage pas.", x + 4, y + 50);
    }
  }
  doc.save(`qr-specialites-${slug(title) || "campagne"}.pdf`);
}
