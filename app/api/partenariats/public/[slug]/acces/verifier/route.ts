import { NextResponse } from "next/server";
import { z } from "zod";
import { getPartenariatOffreBySlug } from "@/app/lib/partenariats-db";
import { verifyFamilleAcces } from "@/app/lib/partenariats-famille-acces";

const BodySchema = z.object({ email: z.string().trim().max(200), code: z.string().trim().max(12) });

type Ctx = { params: Promise<{ slug: string }> };

/** Limite mémoire par IP, en plus des 5 essais par code. */
const recent = new Map<string, number[]>();
const WINDOW_MS = 10 * 60 * 1000;
const MAX_PER_WINDOW = 20;

export async function POST(req: Request, ctx: Ctx) {
  try {
    const { slug } = await ctx.params;
    const ip =
      req.headers.get("x-forwarded-for")?.split(",")[0]?.trim() || req.headers.get("x-real-ip") || "unknown";
    const now = Date.now();
    const hits = (recent.get(ip) || []).filter((t) => now - t < WINDOW_MS);
    if (hits.length >= MAX_PER_WINDOW) {
      return NextResponse.json({ error: "Trop d’essais. Réessayez dans quelques minutes." }, { status: 429 });
    }
    hits.push(now);
    recent.set(ip, hits);
    if (recent.size > 5000) {
      for (const [k, h] of recent) if (!h.some((t) => now - t < WINDOW_MS)) recent.delete(k);
    }
    const body = BodySchema.parse(await req.json());
    const offre = await getPartenariatOffreBySlug(slug);
    if (!offre || !offre.enabled || offre.kind !== "inscription") {
      return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    }
    const r = await verifyFamilleAcces({
      etabId: offre.etablissementId,
      offreId: offre.id,
      email: body.email,
      code: body.code,
    });
    if (!r.ok) return NextResponse.json({ error: r.error }, { status: 400 });
    return NextResponse.json({ ok: true, sessionToken: r.sessionToken });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Code invalide." }, { status: 400 });
    console.error("[partenariats/acces/verifier]", e);
    return NextResponse.json({ error: "Vérification impossible pour le moment." }, { status: 500 });
  }
}
