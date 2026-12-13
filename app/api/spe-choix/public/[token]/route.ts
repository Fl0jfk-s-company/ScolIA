import { NextResponse } from "next/server";
import { z } from "zod";
import {
  eleveChoose,
  eleveRemove,
  eleveSetValidation,
  getEleveDossier,
  publicSpeError,
} from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ token: string }> };
const NO_STORE = { "Cache-Control": "no-store" };

export async function GET(_req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const dossier = await getEleveDossier(token);
    if (!dossier) return NextResponse.json({ error: "Lien invalide ou expiré." }, { status: 404, headers: NO_STORE });
    return NextResponse.json({ dossier }, { headers: NO_STORE });
  } catch (e) {
    console.error("[spe-choix/public GET]", e);
    return NextResponse.json({ error: "Indisponible." }, { status: 500, headers: NO_STORE });
  }
}

const Body = z.discriminatedUnion("action", [
  z.object({ action: z.literal("choisir"), creneauId: z.string().uuid() }),
  z.object({ action: z.literal("retirer"), creneauId: z.string().uuid() }),
  z.object({ action: z.literal("valider") }),
  z.object({ action: z.literal("rouvrir") }),
]);

export async function POST(req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const body = Body.parse(await req.json());
    if (body.action === "choisir") await eleveChoose(token, body.creneauId);
    else if (body.action === "retirer") await eleveRemove(token, body.creneauId);
    else await eleveSetValidation(token, body.action === "valider");
    const dossier = await getEleveDossier(token);
    return NextResponse.json({ ok: true, dossier }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Demande invalide." }, { status: 400, headers: NO_STORE });
    console.error("[spe-choix/public POST]", e);
    return NextResponse.json({ error: publicSpeError(e) }, { status: 400, headers: NO_STORE });
  }
}
