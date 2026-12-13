import { NextResponse } from "next/server";
import { z } from "zod";
import { publicErrorMessage } from "@/app/lib/partenariats-parcours";
import { getPartnerSpace, resolvePartner } from "@/app/lib/partenariats-parcours-db";
import { CreneauActionSchema, runCreneauAction } from "@/app/lib/partenariats-creneau-actions";

type Ctx = { params: Promise<{ token: string }> };

const NOT_FOUND = { error: "Lien invalide ou désactivé." };

/** Espace du partenaire (lien secret) : ses créneaux et le nom + la classe des élèves placés. */
export async function GET(_req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const space = await getPartnerSpace(token);
    if (!space) return NextResponse.json(NOT_FOUND, { status: 404 });
    return NextResponse.json({ space }, { headers: { "Cache-Control": "no-store" } });
  } catch (e) {
    console.error("[partenariats/partenaire]", e);
    return NextResponse.json({ error: "Espace indisponible." }, { status: 500 });
  }
}

/** Ajouter, modifier, annuler un créneau ; déplacer un élève vers un autre créneau. */
export async function POST(req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const access = await resolvePartner(token);
    if (!access) return NextResponse.json(NOT_FOUND, { status: 404 });
    const input = CreneauActionSchema.parse(await req.json());
    const r = await runCreneauAction({
      etabId: access.etabId,
      offre: { id: access.offre.id, title: access.offre.title, creneauxLabel: access.offre.creneauxLabel },
      actor: "partenaire",
      input,
    });
    return NextResponse.json({ ok: true, ...r });
  } catch (e) {
    if (e instanceof z.ZodError) {
      return NextResponse.json({ error: e.issues[0]?.message || "Données invalides." }, { status: 400 });
    }
    console.error("[partenariats/public]", e);
    const msg = publicErrorMessage(e);
    return NextResponse.json({ error: msg }, { status: 400 });
  }
}
