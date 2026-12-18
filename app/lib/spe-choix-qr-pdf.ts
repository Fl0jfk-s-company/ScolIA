/** Planches de QR codes par classe (généré dans le navigateur ; liens jamais conservés côté serveur). */
export type QrCard = {
  nom: string;
  prenom: string;
  classe: string;
  url: string;
  /** Relance : où en est l'élève (affiché sur la carte et dans la liste du professeur). */
  statut?: { aucun: boolean; label: string; detail?: string };
};

const slug = (s: string) =>
  s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 50);

const RED: [number, number, number] = [190, 18, 60];
const AMBER: [number, number, number] = [180, 83, 9];

/**
 * `relance` : PDF des élèves qui n'ont pas validé. Chaque classe commence par une liste pour le
 * professeur (qui n'a rien choisi, qui est en cours), puis les QR à redistribuer.
 */
export async function exportQrSheetsPdf(title: string, cards: QrCard[], opts: { relance?: boolean } = {}): Promise<void> {
  const [{ jsPDF }, QRCode] = await Promise.all([import("jspdf"), import("qrcode")]);
  const doc = new jsPDF({ unit: "mm", format: "a4", compress: true });
  const W = doc.internal.pageSize.getWidth();
  const H = doc.internal.pageSize.getHeight();
  const cols = 2;
  const rows = 4;
  const margin = 10;
  const cellW = (W - margin * 2) / cols;
  const cellH = 68;
  const byClass = new Map<string, QrCard[]>();
  for (const c of cards) (byClass.get(c.classe || "—") ?? byClass.set(c.classe || "—", []).get(c.classe || "—")!).push(c);
  let first = true;
  const newPage = () => {
    if (!first) doc.addPage();
    first = false;
  };
  for (const [classe, list] of [...byClass.entries()].sort(([a], [b]) => a.localeCompare(b, "fr", { numeric: true }))) {
    list.sort((a, b) => a.nom.localeCompare(b.nom, "fr") || a.prenom.localeCompare(b.prenom, "fr"));

    if (opts.relance) {
      // Page « professeur » : la liste des élèves à relancer, avec leur état exact.
      newPage();
      const aucun = list.filter((c) => c.statut?.aucun).length;
      doc.setFont("helvetica", "bold");
      doc.setFontSize(15);
      doc.setTextColor(15, 23, 42);
      doc.text(`${classe} — élèves qui n'ont pas validé`, margin, 18);
      doc.setFont("helvetica", "normal");
      doc.setFontSize(10);
      doc.setTextColor(71, 85, 105);
      doc.text(title, margin, 25);
      doc.text(
        `${list.length} élève${list.length > 1 ? "s" : ""} : ${aucun} sans aucun choix, ${list.length - aucun} en cours (choix non validés).`,
        margin,
        31,
      );
      doc.text(
        doc.splitTextToSize(
          "Merci de remettre à chacun son QR code (pages suivantes, à découper) : il le scanne, complète ses choix puis appuie sur « Valider ». Les anciens QR de ces élèves ne fonctionnent plus.",
          W - margin * 2,
        ),
        margin,
        37,
      );
      let y = 52;
      doc.setFontSize(9);
      doc.setFont("helvetica", "bold");
      doc.setTextColor(100, 116, 139);
      doc.text("ÉLÈVE", margin, y);
      doc.text("ÉTAT", margin + 70, y);
      doc.text("DÉJÀ CHOISI", margin + 120, y);
      y += 2;
      for (const c of list) {
        doc.setFontSize(8);
        const detail = doc.splitTextToSize(c.statut?.detail ?? "—", W - margin - (margin + 120));
        const h = Math.max(7, detail.length * 4 + 3);
        if (y + h > H - 12) {
          doc.addPage();
          y = 16;
        }
        doc.setDrawColor(226, 232, 240);
        doc.line(margin, y, W - margin, y);
        doc.setFont("helvetica", "bold");
        doc.setFontSize(10);
        doc.setTextColor(15, 23, 42);
        doc.text(`${c.nom.toUpperCase()} ${c.prenom}`, margin, y + 5);
        doc.setTextColor(...(c.statut?.aucun ? RED : AMBER));
        doc.text(c.statut?.label ?? "", margin + 70, y + 5);
        doc.setFont("helvetica", "normal");
        doc.setFontSize(8);
        doc.setTextColor(71, 85, 105);
        doc.text(detail, margin + 120, y + 5);
        y += h;
      }
    }

    for (let i = 0; i < list.length; i++) {
      if (i % (cols * rows) === 0) {
        newPage();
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
      if (c.statut) {
        doc.setFont("helvetica", "bold");
        doc.setFontSize(10);
        doc.setTextColor(...(c.statut.aucun ? RED : AMBER));
        doc.text(c.statut.label, x + 4, y + 50);
        doc.setFont("helvetica", "normal");
        doc.setFontSize(8);
        doc.setTextColor(71, 85, 105);
        const hint = c.statut.aucun
          ? "Tu n'as encore rien choisi : fais tes choix puis valide."
          : `Déjà choisi : ${c.statut.detail ?? "—"}. Complète si besoin puis appuie sur « Valider ».`;
        doc.text(doc.splitTextToSize(hint, cellW - 10).slice(0, 2), x + 4, y + 55);
      }
      doc.setFont("helvetica", "normal");
      doc.setFontSize(7);
      doc.setTextColor(148, 163, 184);
      doc.text("Personnel : ne le partage pas.", x + 4, c.statut ? y + 63 : y + 50);
    }
  }
  const nom = opts.relance ? `relance-specialites-${slug(title) || "campagne"}` : `qr-specialites-${slug(title) || "campagne"}`;
  doc.save(`${nom}.pdf`);
}
