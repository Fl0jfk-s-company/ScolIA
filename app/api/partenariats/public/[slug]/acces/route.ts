import { NextResponse } from "next/server";
import { z } from "zod";
import { getPartenariatOffreBySlug } from "@/app/lib/partenariats-db";
import { startFamilleAcces } from "@/app/lib/partenariats-famille-acces";
import { sendFamilleAccesCode } from "@/app/lib/partenariats-mail";
import { isInscriptionWindowOpen } from "@/app/lib/partenariats-types";

const BodySchema = z.object({ email: z.string().trim().max(200) });

type Ctx = { params: Promise<{ slug: string }> };

/** Rate-limit mémoire par IP (en plus des limites par e-mail en base). */
const recent = new Map<string, number[]>();
const WINDOW_MS = 10 * 60 * 1000;
const MAX_PER_WINDOW = 10;

/** Même réponse que l’adresse soit connue ou non : on ne révèle pas qui est dans l’établissement. */
const NEUTRAL =
  "Si cette adresse est connue de l’établissement, vous allez recevoir un code par e-mail dans quelques instants. Pensez à regarder dans les indésirables ; un nouveau code peut être demandé après une minute.";

export async function POST(req: Request, ctx: Ctx) {
  try {
    const { slug } = await ctx.params;
    const ip =
      req.headers.get("x-forwarded-for")?.split(",")[0]?.trim() || req.headers.get("x-real-ip") || "unknown";
    const now = Date.now();
    const hits = (recent.get(ip) || []).filter((t) => now - t < WINDOW_MS);
    if (hits.length >= MAX_PER_WINDOW) {
      return NextResponse.json({ error: "Trop de demandes. Réessayez dans quelques minutes." }, { status: 429 });
    }
    hits.push(now);
    recent.set(ip, hits);
    if (recent.size > 5000) {
      for (const [k, v] of recent) if (!v.some((t) => now - t < WINDOW_MS)) recent.delete(k);
    }

    const { email } = BodySchema.parse(await req.json());
    const offre = await getPartenariatOffreBySlug(slug);
    if (!offre || !offre.enabled || offre.kind !== "inscription") {
      return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    }
    if (!isInscriptionWindowOpen(offre)) {
      return NextResponse.json({ error: "Les inscriptions sont fermées pour cette offre." }, { status: 400 });
    }
    const r = await startFamilleAcces({ etabId: offre.etablissementId, offreId: offre.id, email });
    if (r.kind === "sent") {
      // Envoi sans attendre : le temps de réponse ne révèle pas si l’adresse est connue.
      void sendFamilleAccesCode({ email: r.email, code: r.code, offreTitle: offre.title });
    }
    return NextResponse.json({ ok: true, message: NEUTRAL });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Adresse e-mail invalide." }, { status: 400 });
    console.error("[partenariats/acces]", e);
    return NextResponse.json({ error: "Envoi impossible pour le moment." }, { status: 500 });
  }
}
