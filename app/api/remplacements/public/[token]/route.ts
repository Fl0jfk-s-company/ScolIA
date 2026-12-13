import { NextResponse } from "next/server";
import { z } from "zod";
import {
  getInvitationByToken,
  marquerOuvert,
  publicRemplacementError,
  saveReponse,
} from "@/app/lib/remplacements-db";
import { clientIpFromRequest, createMemoryRateLimiter } from "@/app/lib/memory-rate-limit";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ token: string }> };
const NO_STORE = { "Cache-Control": "no-store" };

// 30 requêtes / 5 min par IP + jeton.
const limiter = createMemoryRateLimiter({ windowMs: 5 * 60_000, max: 30, name: "remplacements-public" });

// Second quota par IP seule : 120 requêtes / 5 min (tous jetons confondus).
const limiterIp = createMemoryRateLimiter({ windowMs: 5 * 60_000, max: 120, name: "remplacements-public-ip" });

async function limited(req: Request, token: string): Promise<NextResponse | null> {
  const ip = clientIpFromRequest(req);
  const okIp = await limiterIp.allow(ip);
  const okToken = await limiter.allow(`${ip}:${token.slice(0, 120)}`);
  if (okIp && okToken) return null;
  return NextResponse.json({ error: "Trop de requêtes, réessayez dans quelques minutes." }, { status: 429, headers: NO_STORE });
}

export async function GET(req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const rl = await limited(req, token);
    if (rl) return rl;
    const invitation = await getInvitationByToken(token);
    if (!invitation) return NextResponse.json({ error: "Lien invalide ou expiré." }, { status: 404, headers: NO_STORE });
    await marquerOuvert(token);
    return NextResponse.json({ invitation }, { headers: NO_STORE });
  } catch (e) {
    console.error("[remplacements/public GET]", e instanceof Error ? e.message : "erreur");
    return NextResponse.json({ error: "Indisponible." }, { status: 500, headers: NO_STORE });
  }
}

const Body = z.object({
  refusTotal: z.boolean().optional(),
  reponses: z.array(z.object({ creneauId: z.string().uuid(), disponible: z.boolean() })).max(50).optional(),
});

export async function POST(req: Request, ctx: Ctx) {
  try {
    const { token } = await ctx.params;
    const rl = await limited(req, token);
    if (rl) return rl;
    const body = Body.parse(await req.json());
    if (!(await getInvitationByToken(token))) {
      return NextResponse.json({ error: "Lien invalide ou expiré." }, { status: 404, headers: NO_STORE });
    }
    await saveReponse(token, body);
    const invitation = await getInvitationByToken(token);
    if (!invitation) return NextResponse.json({ error: "Lien invalide ou expiré." }, { status: 404, headers: NO_STORE });
    return NextResponse.json({ invitation }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Demande invalide." }, { status: 400, headers: NO_STORE });
    console.error("[remplacements/public POST]", e instanceof Error ? e.message : "erreur");
    return NextResponse.json({ error: publicRemplacementError(e) }, { status: 400, headers: NO_STORE });
  }
}
