import * as XLSX from "xlsx";
import { NextResponse } from "next/server";
import { z } from "zod";
import { requireModule } from "@/app/lib/intranet-auth";
import { getPortesOuvertesArchive } from "@/app/lib/portes-ouvertes-archive";
import { listAvisRows } from "@/app/lib/portes-ouvertes-avis";
import { PORTES_OUVERTES_CYCLE_LABELS } from "@/app/lib/portes-ouvertes-types";

/** Export Excel d'une session archivée : inscrits, équipes, avis. Mêmes droits que la relecture de l'archive. */
type ArchRow = Record<string, unknown>;

const s = (v: unknown) => (typeof v === "string" ? v : "");
const ROLE_LABELS: Record<string, string> = {
  ambassadeur: "Ambassadeur",
  enseignant: "Enseignant",
  personnel: "Personnel",
};

function paris(v: unknown, withTime = true): string {
  const raw = v instanceof Date ? v.toISOString() : s(v);
  if (!raw) return "";
  const d = new Date(raw);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleString("fr-FR", {
    timeZone: "Europe/Paris",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    ...(withTime ? { hour: "2-digit", minute: "2-digit" } : {}),
  });
}

function cycleLabel(v: unknown): string {
  const c = s(v) as keyof typeof PORTES_OUVERTES_CYCLE_LABELS;
  return PORTES_OUVERTES_CYCLE_LABELS[c] ?? s(v);
}

/** Protection contre l'injection de formules dans Excel. */
function safe(rows: unknown[][]): unknown[][] {
  return rows.map((row) =>
    row.map((c) => (typeof c === "string" && /^[=+\-@\t\r]/.test(c) ? `'${c}` : c)),
  );
}

function sheet(header: string[], rows: unknown[][], widths: number[]): XLSX.WorkSheet {
  const ws = XLSX.utils.aoa_to_sheet([header, ...safe(rows)]);
  ws["!cols"] = widths.map((wch) => ({ wch }));
  return ws;
}

export async function GET(req: Request) {
  const gate = await requireModule("evenements");
  if (!gate.ok) return gate.response;
  const id = new URL(req.url).searchParams.get("id") || "";
  if (!z.string().uuid().safeParse(id).success) {
    return NextResponse.json({ error: "Archive manquante." }, { status: 400 });
  }
  try {
    const archive = await getPortesOuvertesArchive(id);
    if (!archive) return NextResponse.json({ error: "Archive introuvable." }, { status: 404 });
    const avis = await listAvisRows(id);

    const slots = new Map<string, ArchRow>(archive.slots.map((sl) => [s(sl.id), sl]));
    const slotStart = (r: ArchRow) => s(slots.get(s(r.slotId))?.startAt) || s(r.slotStartAt);
    const slotLabel = (r: ArchRow) => s(slots.get(s(r.slotId))?.label) || s(r.slotLabel);

    const regs = [...archive.registrations].sort(
      (a, b) =>
        slotStart(a).localeCompare(slotStart(b)) ||
        s(a.lastName).localeCompare(s(b.lastName), "fr"),
    );
    const inscrits = regs.map((r) => [
      paris(slotStart(r)),
      slotLabel(r),
      cycleLabel(r.cycle),
      s(r.lastName),
      s(r.firstName),
      s(r.email),
      s(r.phone),
      [s(r.childFirstName), s(r.childLastName)].filter(Boolean).join(" "),
      s(r.classeSouhaitee),
      r.visitedAt ? "oui" : "non",
      s(r.source) === "accueil" ? "Accueil" : "En ligne",
      paris(r.createdAt),
    ]);

    const staff = [...archive.staff].sort((a, b) => {
      const sa = s(slots.get(s(a.slotId))?.startAt);
      const sb = s(slots.get(s(b.slotId))?.startAt);
      return sa.localeCompare(sb) || s(a.displayName).localeCompare(s(b.displayName), "fr");
    });
    const equipes = staff.map((m) => {
      const sl = slots.get(s(m.slotId));
      return [
        paris(sl?.startAt),
        s(sl?.label),
        cycleLabel(sl?.cycle),
        ROLE_LABELS[s(m.role)] ?? s(m.role),
        s(m.displayName),
      ];
    });

    const avisRows = [...avis]
      .sort((a, b) => (a.lastName || "").localeCompare(b.lastName || "", "fr"))
      .map((a) => [
        a.lastName,
        a.firstName,
        a.email,
        a.childLabel ?? "",
        cycleLabel(a.cycle),
        a.visited ? "oui" : "non",
        a.sentAt ? paris(a.sentAt) : "non envoyé",
        typeof a.score === "number" ? a.score : "",
        a.comment ?? "",
        a.answeredAt ? paris(a.answeredAt) : "",
      ]);

    const wb = XLSX.utils.book_new();
    XLSX.utils.book_append_sheet(
      wb,
      sheet(
        [
          "Créneau",
          "Libellé",
          "Établissement",
          "Nom",
          "Prénom",
          "E-mail",
          "Téléphone",
          "Enfant",
          "Classe souhaitée",
          "Venu",
          "Inscription",
          "Inscrit le",
        ],
        inscrits,
        [17, 22, 14, 18, 16, 30, 16, 24, 16, 7, 11, 17],
      ),
      "Inscrits",
    );
    XLSX.utils.book_append_sheet(
      wb,
      sheet(["Créneau", "Libellé", "Établissement", "Rôle", "Nom"], equipes, [17, 22, 14, 14, 28]),
      "Équipes",
    );
    XLSX.utils.book_append_sheet(
      wb,
      sheet(
        [
          "Nom",
          "Prénom",
          "E-mail",
          "Enfant",
          "Établissement",
          "Venu",
          "Mail de suivi",
          "Note /10",
          "Commentaire",
          "Répondu le",
        ],
        avisRows,
        [18, 16, 30, 24, 14, 7, 17, 9, 50, 17],
      ),
      "Avis",
    );
    const buf = XLSX.write(wb, { type: "buffer", bookType: "xlsx" }) as Buffer;
    const day = archive.sessionStartAt
      ? archive.sessionStartAt.toISOString().slice(0, 10)
      : archive.archivedAt.toISOString().slice(0, 10);
    return new NextResponse(new Uint8Array(buf), {
      headers: {
        "Cache-Control": "private, no-store, max-age=0",
        "Content-Type": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "Content-Disposition": `attachment; filename="portes-ouvertes-${day}.xlsx"`,
      },
    });
  } catch (e) {
    console.error("[portes-ouvertes archive export]", e instanceof Error ? e.message : e);
    return NextResponse.json({ error: "Export impossible." }, { status: 500 });
  }
}
