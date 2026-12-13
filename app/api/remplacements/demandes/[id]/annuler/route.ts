import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { annulerDemande, publicRemplacementError, RemplacementError } from "@/app/lib/remplacements-db";
import { createMemoryRateLimiter } from "@/app/lib/memory-rate-limit";
import { notifierAnnulation } from "@/app/lib/remplacements-notify";

export const dynamic = "force-dynamic";
export const maxDuration = 60;
const limiter = createMemoryRateLimiter({ windowMs: 10 * 60_000, max: 20, name: "remplacements-annuler" });
type Ctx = { params: Promise<{ id: string }> };

const Body = z.object({
  canaux: z.object({ email: z.boolean(), sms: z.boolean(), push: z.boolean() }),
});

export async function POST(req: Request, ctx: Ctx) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const id = z.string().uuid().safeParse((await ctx.params).id);
    if (!id.success) return jsonError("Demande introuvable.", 404);
    if (!(await limiter.allow(gate.actor.userId))) return jsonError("Trop d'actions en peu de temps : réessayez dans quelques minutes.", 429);
    const body = Body.parse(await req.json());
    const notifs = await annulerDemande(id.data, gate.actor.userId);
    let resultats: Awaited<ReturnType<typeof notifierAnnulation>> = [];
    try {
      resultats = await notifierAnnulation({
        demandeId: id.data,
        notifs,
        canaux: body.canaux,
        actor: { userId: gate.actor.userId, etablissementId: gate.actor.etablissementId, email: gate.actor.email },
      });
    } catch (e) {
      console.error("[remplacements/annuler] notification", e instanceof Error ? e.message : "erreur");
    }
    return NextResponse.json({ resultats }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return jsonError("Données invalides.");
    console.error("[remplacements/annuler]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e), e instanceof RemplacementError && /introuvable/i.test(e.message) ? 404 : 400);
  }
}
