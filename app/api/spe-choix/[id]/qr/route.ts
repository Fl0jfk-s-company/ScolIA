import { NextResponse } from "next/server";
import { z } from "zod";
import { requireDomainPlanningSettingsAdmin } from "@/app/lib/domain-planning-auth";
import { issueEleveLinks } from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ id: string }> };

const Body = z.object({
  classes: z.array(z.string().max(40)).max(60).optional(),
  eleveIds: z.array(z.string().uuid()).max(500).optional(),
  /** true = ne génère que pour les élèves sans QR (les QR déjà imprimés restent valables). */
  onlyMissing: z.boolean(),
});

/**
 * Génère des liens personnels (QR). Les liens ne sont jamais relisibles ensuite (seule l'empreinte
 * est stockée) : la réponse est envoyée une seule fois, le PDF des planches se fait côté navigateur.
 */
export async function POST(req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id } = await ctx.params;
    const body = Body.parse(await req.json());
    const liens = await issueEleveLinks(z.string().uuid().parse(id), body, gate.ctx.userId);
    return NextResponse.json({ liens }, { headers: { "Cache-Control": "no-store" } });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Données invalides." }, { status: 400 });
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}
