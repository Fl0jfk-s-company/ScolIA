import { NextResponse } from "next/server";
import { requireFoyersGate } from "@/app/lib/foyers-import/access";
import {
  listFoyerRattachementSuggestions,
  rattacherEleveAuFoyer,
} from "@/app/lib/foyer-fratrie";

export const runtime = "nodejs";

type Ctx = { params: Promise<{ id: string }> };

/** Journal sans données personnelles (les erreurs SQL contiennent les paramètres). */
function errCode(err: unknown): string {
  const code = (err as { code?: unknown } | null)?.code;
  if (typeof code === "string") return code;
  return err instanceof Error ? err.name : "error";
}

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/**
 * Foyers existants qui partagent un e-mail avec la famille de l'élève
 * (ex. préinscription d'un enfant dont le parent a déjà un enfant chez nous).
 * Même droits que les actions foyer du dossier (structure + section famille).
 */
export async function GET(_req: Request, ctx: Ctx) {
  try {
    const gate = await requireFoyersGate();
    if (!gate.ok) return gate.response;
    const { id } = await ctx.params;
    if (!UUID_RE.test(id)) return NextResponse.json({ suggestions: [] });
    const suggestions = await listFoyerRattachementSuggestions({
      etablissementId: gate.etablissementId,
      eleveId: id,
    });
    return NextResponse.json({ suggestions });
  } catch (err) {
    console.error("[eleves/foyer-rattachement] GET", errCode(err));
    return NextResponse.json({ error: "Erreur serveur." }, { status: 500 });
  }
}

/** Rattachement confirmé par le personnel : jamais automatique. */
export async function POST(req: Request, ctx: Ctx) {
  try {
    const gate = await requireFoyersGate();
    if (!gate.ok) return gate.response;
    const { id } = await ctx.params;
    const body = (await req.json().catch(() => ({}))) as { foyerId?: unknown };
    const foyerId = String(body.foyerId || "").trim();
    if (!UUID_RE.test(id) || !UUID_RE.test(foyerId)) {
      return NextResponse.json({ error: "Requête invalide." }, { status: 400 });
    }
    const res = await rattacherEleveAuFoyer({
      etablissementId: gate.etablissementId,
      eleveId: id,
      foyerId,
    });
    if (!res.ok) return NextResponse.json({ error: res.error }, { status: res.status });

    const { recordEleveAccessAudit } = await import("@/app/lib/eleve-dossier-access");
    await recordEleveAccessAudit({
      etablissementId: gate.etablissementId,
      actorUserId: gate.actorUserId,
      resourceType: "fiche_foyer",
      resourceId: foyerId,
      eleveId: id,
      action: "link",
      metadata: { doublonRetire: res.doublonRetireFoyerIds },
    });
    const { recordFoyerChanged } = await import("@/app/lib/eleve-core/port");
    await recordFoyerChanged(
      { etablissementId: gate.etablissementId, eleveId: id, foyerId, action: "rattacher_foyer_existant" },
      { actorUserId: gate.actorUserId },
    );
    const { cacheInvalidateElevesDossiers } = await import("@/app/lib/valkey-cache");
    void cacheInvalidateElevesDossiers(gate.etablissementId).catch(() => undefined);

    return NextResponse.json({
      success: true,
      doublonRetire: res.doublonRetireFoyerIds.length > 0,
      ancienFoyerConserve: res.ancienFoyerConserve,
    });
  } catch (err) {
    console.error("[eleves/foyer-rattachement] POST", errCode(err));
    return NextResponse.json({ error: "Erreur serveur." }, { status: 500 });
  }
}
