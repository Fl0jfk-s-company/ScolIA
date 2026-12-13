/** PDF « qui ai-je par créneau » : une section par professeur (généré dans le navigateur). */
import type { SpeOverview } from "@/app/lib/spe-choix-db";

const TZ = "Europe/Paris";
const hm = (iso: string) =>
  new Date(iso).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: TZ }).replace(":", "h");
const dayFr = (iso: string) =>
  new Date(iso).toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", timeZone: TZ });

const slug = (s: string) =>
  s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 50);

export function listProfs(ov: SpeOverview): string[] {
  return [...new Set(ov.creneaux.map((c) => c.prof.trim() || "Sans professeur"))].sort((a, b) => a.localeCompare(b, "fr"));
}

/** `prof` = un seul professeur ; sinon tous (une nouvelle page par professeur). */
export async function exportProfPlanningPdf(ov: SpeOverview, prof?: string): Promise<void> {
  const { jsPDF } = await import("jspdf");
  const doc = new jsPDF({ unit: "mm", format: "a4", compress: true });
  const H = doc.internal.pageSize.getHeight();
  const M = 15;
  const profs = prof ? [prof] : listProfs(ov);
  let first = true;

  for (const p of profs) {
    const mine = ov.creneaux
      .filter((c) => (c.prof.trim() || "Sans professeur") === p)
      .sort((a, b) => a.startsAt.localeCompare(b.startsAt) || a.spe.localeCompare(b.spe));
    if (mine.length === 0) continue;
    if (!first) doc.addPage();
    first = false;
    let y = 0;
    const header = (suite: boolean) => {
      doc.setFont("helvetica", "bold");
      doc.setFontSize(15);
      doc.setTextColor(15, 23, 42);
      doc.text(`${p}${suite ? " (suite)" : ""}`, M, 18);
      doc.setFont("helvetica", "normal");
      doc.setFontSize(10);
      doc.setTextColor(71, 85, 105);
      const day = ov.campagne.eventDate
        ? new Date(`${ov.campagne.eventDate}T12:00:00Z`).toLocaleDateString("fr-FR", {
            weekday: "long", day: "numeric", month: "long", year: "numeric", timeZone: TZ,
          })
        : dayFr(mine[0].startsAt);
      doc.text(`${ov.campagne.title} — ${day}`, M, 24);
      y = 33;
    };
    const room = (h: number) => {
      if (y + h > H - M) {
        doc.addPage();
        header(true);
      }
    };
    header(false);

    for (const c of mine) {
      const eleves = [...(ov.inscritsParCreneau[c.id] || [])].sort(
        (a, b) => a.classe.localeCompare(b.classe, "fr", { numeric: true }) || a.nom.localeCompare(b.nom, "fr") || a.prenom.localeCompare(b.prenom, "fr"),
      );
      room(16);
      doc.setFillColor(241, 245, 249);
      doc.rect(M, y - 5, 180, 8, "F");
      doc.setFont("helvetica", "bold");
      doc.setFontSize(11);
      doc.setTextColor(15, 23, 42);
      doc.text(`${hm(c.startsAt)}-${hm(c.endsAt)} · ${c.spe}${c.location ? ` · ${c.location}` : ""}`, M + 2, y);
      doc.setFont("helvetica", "normal");
      doc.setFontSize(9);
      doc.text(`${eleves.length} élève${eleves.length > 1 ? "s" : ""} / ${c.places} places`, M + 178, y, { align: "right" });
      y += 7;
      doc.setFontSize(10);
      doc.setTextColor(30, 41, 59);
      if (eleves.length === 0) {
        doc.setTextColor(148, 163, 184);
        doc.text("Aucun élève inscrit.", M + 4, y);
        y += 7;
      }
      for (const e of eleves) {
        room(6);
        doc.setDrawColor(148, 163, 184);
        doc.rect(M + 2, y - 3, 3.2, 3.2);
        doc.setTextColor(30, 41, 59);
        doc.text(`${e.nom.toUpperCase()} ${e.prenom}`, M + 8, y);
        doc.setTextColor(100, 116, 139);
        doc.text(e.classe, M + 110, y);
        y += 5.5;
      }
      y += 4;
    }
  }
  if (first) throw new Error("Aucun créneau à exporter.");
  doc.save(`specialites-${prof ? slug(prof) : "professeurs"}-${slug(ov.campagne.title) || "campagne"}.pdf`);
}

/** PDF par classe : pour chaque élève, les spécialités choisies (une page par classe, format paysage). */
export async function exportClassePdf(ov: SpeOverview, classe?: string): Promise<void> {
  const { jsPDF } = await import("jspdf");
  const doc = new jsPDF({ unit: "mm", format: "a4", orientation: "landscape", compress: true });
  const W = doc.internal.pageSize.getWidth();
  const H = doc.internal.pageSize.getHeight();
  const M = 12;
  const max = ov.campagne.maxChoix;
  const byCreneau = new Map(ov.creneaux.map((c) => [c.id, c]));
  const choixParEleve = new Map<string, Array<(typeof ov.creneaux)[number]>>();
  for (const [cid, list] of Object.entries(ov.inscritsParCreneau)) {
    const cr = byCreneau.get(cid);
    if (!cr) continue;
    for (const e of list) (choixParEleve.get(e.eleveId) ?? choixParEleve.set(e.eleveId, []).get(e.eleveId)!).push(cr);
  }
  const classes = classe
    ? [classe]
    : [...new Set(ov.eleves.map((e) => e.classe || "Sans classe"))].sort((a, b) => a.localeCompare(b, "fr", { numeric: true }));
  const nameW = 52;
  const colW = (W - M * 2 - nameW) / max;
  let first = true;

  for (const cl of classes) {
    const eleves = ov.eleves.filter((e) => (e.classe || "Sans classe") === cl);
    if (eleves.length === 0) continue;
    if (!first) doc.addPage();
    first = false;
    let y = 0;
    const header = (suite: boolean) => {
      doc.setFont("helvetica", "bold");
      doc.setFontSize(14);
      doc.setTextColor(15, 23, 42);
      doc.text(`${cl}${suite ? " (suite)" : ""} — ${ov.campagne.title}`, M, 14);
      doc.setFontSize(8);
      doc.setFillColor(226, 232, 240);
      doc.rect(M, 19, W - M * 2, 6, "F");
      doc.text("Élève", M + 2, 23.2);
      for (let i = 0; i < max; i++) doc.text(`Choix ${i + 1}`, M + nameW + i * colW + 2, 23.2);
      y = 30;
    };
    header(false);
    for (const e of eleves) {
      const choix = (choixParEleve.get(e.id) ?? []).sort((a, b) => a.startsAt.localeCompare(b.startsAt));
      const cells = choix.map((c) =>
        doc.splitTextToSize(`${hm(c.startsAt)}-${hm(c.endsAt)} ${c.spe}${c.prof ? ` (${c.prof})` : ""}`, colW - 3) as string[],
      );
      const lines = Math.max(1, ...cells.map((c) => c.length));
      const h = lines * 3.6 + 2.4;
      if (y + h > H - M) {
        doc.addPage();
        header(true);
      }
      doc.setFont("helvetica", "bold");
      doc.setFontSize(8.5);
      doc.setTextColor(15, 23, 42);
      doc.text(`${e.nom.toUpperCase()} ${e.prenom}`, M + 2, y + 3);
      doc.setFont("helvetica", "normal");
      doc.setFontSize(8);
      if (choix.length === 0) {
        doc.setTextColor(190, 18, 60);
        doc.text("Aucun choix", M + nameW + 2, y + 3);
      }
      cells.forEach((c, i) => {
        doc.setTextColor(30, 41, 59);
        doc.text(c, M + nameW + i * colW + 2, y + 3);
      });
      if (choix.length > 0 && choix.length < max) {
        doc.setTextColor(190, 18, 60);
        doc.text(e.valide ? "" : "incomplet", M + nameW + choix.length * colW + 2, y + 3);
      }
      doc.setDrawColor(226, 232, 240);
      doc.line(M, y + h - 1, W - M, y + h - 1);
      y += h;
    }
  }
  if (first) throw new Error("Aucune classe à exporter.");
  doc.save(`specialites-classe${classe ? `-${slug(classe)}` : "s"}-${slug(ov.campagne.title) || "campagne"}.pdf`);
}
