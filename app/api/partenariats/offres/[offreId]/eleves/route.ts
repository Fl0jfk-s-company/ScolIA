import { NextResponse } from "next/server";
import { z } from "zod";
import { requireModule } from "@/app/lib/intranet-auth";
import { getPartenariatOffreById, requireEtabId } from "@/app/lib/partenariats-db";
import { addElevesToOffre, searchElevesPourOffre } from "@/app/lib/partenariats-eleves-db";

type Ctx = { params: Promise<{ offreId: string }> };

/** Recherche d’élèves de l’établissement à ajouter à l’offre (?q=nom, prénom ou classe). */
export async function GET(req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId } = await ctx.params;
    const offre = await getPartenariatOffreById(offreId);
    if (!offre) return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    const q = (new URL(req.url).searchParams.get("q") || "").slice(0, 80);
    const etabId = await requireEtabId();
    const eleves = await searchElevesPourOffre(etabId, offreId, q);
    return NextResponse.json({ eleves }, { headers: { "Cache-Control": "no-store" } });
  } catch (e) {
    console.error("[partenariats/eleves]", e);
    return NextResponse.json({ error: "Recherche impossible." }, { status: 500 });
  }
}

const BodySchema = z.object({ eleveIds: z.array(z.string().uuid()).min(1).max(200) });

/** Inscrit directement des élèves de l’établissement (statut « validée »). */
export async function POST(req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId } = await ctx.params;
    const offre = await getPartenariatOffreById(offreId);
    if (!offre) return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    const body = BodySchema.parse(await req.json());
    const etabId = await requireEtabId();
    const r = await addElevesToOffre(etabId, offreId, body.eleveIds);
    return NextResponse.json({ ok: true, added: r.added.length, skipped: r.skipped });
  } catch (e) {
    if (e instanceof z.ZodError) {
      return NextResponse.json({ error: e.issues[0]?.message || "Données invalides." }, { status: 400 });
    }
    console.error("[partenariats/eleves]", e);
    return NextResponse.json({ error: "Ajout impossible." }, { status: 500 });
  }
}
