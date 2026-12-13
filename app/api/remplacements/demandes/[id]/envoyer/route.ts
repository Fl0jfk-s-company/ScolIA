import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { publicRemplacementError, RemplacementError } from "@/app/lib/remplacements-db";
import { createMemoryRateLimiter } from "@/app/lib/memory-rate-limit";
import { envoyerInvitations, MAX_DESTINATAIRES_PAR_ENVOI } from "@/app/lib/remplacements-notify";

export const dynamic = "force-dynamic";
export const maxDuration = 60;
const limiter = createMemoryRateLimiter({ windowMs: 10 * 60_000, max: 10, name: "remplacements-envoyer" });
type Ctx = { params: Promise<{ id: string }> };

const Body = z.object({
  destinataireIds: z.array(z.string().uuid()).min(1).max(500),
  canaux: z.object({ email: z.boolean(), sms: z.boolean(), push: z.boolean() }),
});

export async function POST(req: Request, ctx: Ctx) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const id = z.string().uuid().safeParse((await ctx.params).id);
    if (!id.success) return jsonError("Demande introuvable.", 404);
    if (!(await limiter.allow(gate.actor.userId))) return jsonError("Trop d'envois en peu de temps : réessayez dans quelques minutes.", 429);
    const body = Body.parse(await req.json());
    if (new Set(body.destinataireIds).size > MAX_DESTINATAIRES_PAR_ENVOI) {
      return jsonError(`Pas plus de ${MAX_DESTINATAIRES_PAR_ENVOI} destinataires par envoi.`, 400);
    }
    if (!body.canaux.email && !body.canaux.sms && !body.canaux.push) return jsonError("Choisissez au moins un canal d'envoi.");
    const resultats = await envoyerInvitations({
      demandeId: id.data,
      destinataireIds: body.destinataireIds,
      canaux: body.canaux,
      actor: { userId: gate.actor.userId, etablissementId: gate.actor.etablissementId, email: gate.actor.email },
    });
    return NextResponse.json({ resultats }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return jsonError("Données invalides.");
    console.error("[remplacements/envoyer]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e), e instanceof RemplacementError && /introuvable/i.test(e.message) ? 404 : 400);
  }
}
