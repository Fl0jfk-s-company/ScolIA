import { NextResponse } from "next/server";
import { z } from "zod";
import { requireDomainPlanningSettingsAdmin } from "@/app/lib/domain-planning-auth";
import { addCreneaux, planImport } from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ id: string }> };

const Creneau = z.object({
  spe: z.string().min(1).max(60),
  prof: z.string().max(120).optional(),
  startsAt: z.string(),
  endsAt: z.string(),
  places: z.number().int().min(1).max(500).optional(),
  location: z.string().max(120).optional(),
});

const Body = z.union([
  z.object({ creneaux: z.array(Creneau).min(1).max(600) }),
  z.object({
    import: z.object({
      rows: z.array(z.object({ prof: z.string().max(120), spe: z.string().max(60), horaire: z.string().max(40) })).max(300),
      date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/),
      dureeMin: z.number().int().min(5).max(240),
      dureeParSpe: z.record(z.string(), z.number().int().min(5).max(240)).default({}),
      places: z.number().int().min(1).max(500),
      utcOffsetMinutes: z.number().int().min(-840).max(840),
      /** true = aperçu seulement (rien n'est écrit). */
      apercu: z.boolean().optional(),
    }),
  }),
]);

export async function POST(req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id } = await ctx.params;
    const campagneId = z.string().uuid().parse(id);
    const body = Body.parse(await req.json());
    if ("creneaux" in body) {
      return NextResponse.json({ ajoutes: await addCreneaux(campagneId, body.creneaux) });
    }
    const { apercu, ...opts } = body.import;
    const plan = planImport(opts.rows, opts);
    if (apercu) return NextResponse.json({ nb: plan.creneaux.length, erreurs: plan.erreurs });
    const ajoutes = await addCreneaux(campagneId, plan.creneaux);
    return NextResponse.json({ ajoutes, erreurs: plan.erreurs });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Données invalides." }, { status: 400 });
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}
