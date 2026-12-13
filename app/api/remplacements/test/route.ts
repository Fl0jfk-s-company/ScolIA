import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { publicRemplacementError } from "@/app/lib/remplacements-db";
import { envoyerTest, QuotaDepasseError } from "@/app/lib/remplacements-notify";
import { createMemoryRateLimiter } from "@/app/lib/memory-rate-limit";

export const dynamic = "force-dynamic";

const limiter = createMemoryRateLimiter({ windowMs: 60_000, max: 5, name: "remplacements-test" });
const Body = z.object({ canal: z.enum(["email", "sms"]), phone: z.string().max(40).optional() });

export async function POST(req: Request) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const body = Body.parse(await req.json());
    if (!(await limiter.allow(gate.actor.userId))) return jsonError("Trop d'essais, réessayez dans une minute.", 429);
    const r = await envoyerTest({
      canal: body.canal,
      phone: body.phone,
      actor: { userId: gate.actor.userId, etablissementId: gate.actor.etablissementId, email: gate.actor.email },
    });
    return NextResponse.json(r, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof QuotaDepasseError) return jsonError(e.message, 429);
    if (e instanceof z.ZodError) return jsonError("Données invalides.");
    console.error("[remplacements/test]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e));
  }
}
