import { NextResponse } from "next/server";
import { z } from "zod";
import { publicErrorMessage } from "@/app/lib/partenariats-parcours";
import { familySetCreneau, getFamilyDossier } from "@/app/lib/partenariats-parcours-db";

type Ctx = { params: Promise<{ token: string }> };

/** Dossier d’une famille (lien personnel). */
export async function GET(_req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const dossier = await getFamilyDossier(token);
    if (!dossier) return NextResponse.json({ error: "Lien invalide ou expiré." }, { status: 404 });
    return NextResponse.json({ dossier }, { headers: { "Cache-Control": "no-store" } });
  } catch (e) {
    console.error("[partenariats/dossier]", e);
    return NextResponse.json({ error: "Dossier indisponible." }, { status: 500 });
  }
}

const BodySchema = z.discriminatedUnion("action", [
  z.object({ action: z.literal("choisir"), creneauId: z.string().uuid() }),
  z.object({ action: z.literal("liberer") }),
]);

/** La famille choisit, change ou libère le créneau de son enfant (dans le délai). */
export async function POST(req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const body = BodySchema.parse(await req.json());
    await familySetCreneau(token, body.action === "choisir" ? body.creneauId : null);
    const dossier = await getFamilyDossier(token);
    return NextResponse.json({ ok: true, dossier });
  } catch (e) {
    if (e instanceof z.ZodError) {
      return NextResponse.json({ error: e.issues[0]?.message || "Données invalides." }, { status: 400 });
    }
    console.error("[partenariats/public]", e);
    const msg = publicErrorMessage(e);
    return NextResponse.json({ error: msg }, { status: 400 });
  }
}
