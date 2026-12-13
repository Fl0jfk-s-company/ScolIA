import { NextResponse } from "next/server";
import { z } from "zod";
import { clientIpFromRequest, createMemoryRateLimiter } from "@/app/lib/memory-rate-limit";
import { submitAvisByToken, viewAvisByToken } from "@/app/lib/portes-ouvertes-avis";
import { getTenantAppUrl } from "@/app/lib/tenant-context";

/**
 * Avis d'une famille sur les portes ouvertes (lien personnel reçu par e-mail, sans compte).
 * Le jeton est vérifié côté serveur ; toute cause de refus donne la même réponse.
 */
const HEADERS = {
  "Cache-Control": "no-store",
  "Referrer-Policy": "no-referrer",
  "X-Robots-Tag": "noindex, nofollow",
} as const;
const json = (body: unknown, status = 200) => NextResponse.json(body, { status, headers: HEADERS });
const INVALID = "Ce lien n’est plus valable.";

const ipLimiter = createMemoryRateLimiter({ name: "po-avis-ip", windowMs: 10 * 60 * 1000, max: 60 });

const BodySchema = z.discriminatedUnion("action", [
  z.object({ action: z.literal("view"), token: z.string().min(20).max(100) }),
  z.object({
    action: z.literal("submit"),
    token: z.string().min(20).max(100),
    score: z.number().int().min(0).max(10),
    comment: z.string().max(2000).optional().default(""),
  }),
]);

function sameOriginOk(req: Request): boolean {
  const origin = req.headers.get("origin");
  if (!origin) return true;
  const host = req.headers.get("x-forwarded-host") || req.headers.get("host") || "";
  try {
    return new URL(origin).host === host;
  } catch {
    return false;
  }
}

export async function POST(req: Request) {
  if (!sameOriginOk(req)) return json({ error: INVALID }, 403);
  if (!(await ipLimiter.allow(clientIpFromRequest(req)))) {
    return json({ error: "Trop de tentatives. Réessayez dans quelques minutes." }, 429);
  }
  const parsed = BodySchema.safeParse(await req.json().catch(() => null));
  if (!parsed.success) return json({ error: INVALID }, 400);
  try {
    if (parsed.data.action === "view") {
      const view = await viewAvisByToken(parsed.data.token, await getTenantAppUrl());
      return view ? json({ view }) : json({ error: INVALID }, 404);
    }
    const ok = await submitAvisByToken(parsed.data.token, parsed.data.score, parsed.data.comment);
    return ok ? json({ success: true }) : json({ error: INVALID }, 404);
  } catch (e) {
    console.error("[portes-ouvertes avis public]", e instanceof Error ? e.message : "erreur");
    return json({ error: "Une erreur est survenue. Réessayez plus tard." }, 500);
  }
}
