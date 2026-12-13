import { NextResponse } from "next/server";
import { z } from "zod";
import { requireDomainPlanningSettingsAdmin } from "@/app/lib/domain-planning-auth";
import { deleteCampagne, getOverview, updateCampagne } from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ id: string }> };
const Id = z.string().uuid();

export async function GET(_req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id } = await ctx.params;
    return NextResponse.json(await getOverview(Id.parse(id)));
  } catch (e) {
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}

const Patch = z.object({
  title: z.string().min(1).max(200).optional(),
  description: z.string().max(2000).optional(),
  classes: z.array(z.string().max(40)).max(60).optional(),
  minChoix: z.number().int().min(1).max(20).optional(),
  maxChoix: z.number().int().min(1).max(20).optional(),
  deadline: z.string().nullable().optional(),
  eventDate: z.string().regex(/^\d{4}-\d{2}-\d{2}$/).nullable().optional(),
  status: z.enum(["brouillon", "ouverte", "close"]).optional(),
});

export async function PATCH(req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id } = await ctx.params;
    const campagne = await updateCampagne(Id.parse(id), Patch.parse(await req.json()));
    return NextResponse.json({ campagne });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Données invalides." }, { status: 400 });
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}

export async function DELETE(_req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id } = await ctx.params;
    await deleteCampagne(Id.parse(id));
    return NextResponse.json({ ok: true });
  } catch (e) {
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}
