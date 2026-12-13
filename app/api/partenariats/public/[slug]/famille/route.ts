import { NextResponse } from "next/server";
import { getPartenariatOffreBySlug } from "@/app/lib/partenariats-db";
import { listFamilleForSession, readFamilleSession } from "@/app/lib/partenariats-famille-acces";
import { PARTENARIAT_SESSION_HEADER } from "@/app/lib/partenariats-types";

type Ctx = { params: Promise<{ slug: string }> };

/** Enfants de la famille dont l’e-mail a été vérifié par code. */
export async function GET(req: Request, ctx: Ctx) {
  try {
    const { slug } = await ctx.params;
    const offre = await getPartenariatOffreBySlug(slug);
    if (!offre || !offre.enabled) return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    const session = await readFamilleSession({
      offreId: offre.id,
      token: req.headers.get(PARTENARIAT_SESSION_HEADER),
    });
    if (!session) return NextResponse.json({ error: "Session expirée. Demandez un nouveau code." }, { status: 401 });
    return NextResponse.json(await listFamilleForSession(session, offre));
  } catch (e) {
    console.error("[partenariats/famille]", e);
    return NextResponse.json({ error: "Chargement impossible." }, { status: 500 });
  }
}
