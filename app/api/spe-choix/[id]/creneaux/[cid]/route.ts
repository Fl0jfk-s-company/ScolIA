import { NextResponse } from "next/server";
import { z } from "zod";
import { requireDomainPlanningSettingsAdmin } from "@/app/lib/domain-planning-auth";
import { deleteCreneau, updateCreneau } from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ id: string; cid: string }> };

const Patch = z.object({
  spe: z.string().min(1).max(60).optional(),
  prof: z.string().max(120).optional(),
  startsAt: z.string().optional(),
  endsAt: z.string().optional(),
  places: z.number().int().min(1).max(500).optional(),
  location: z.string().max(120).optional(),
});

export async function PATCH(req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id, cid } = await ctx.params;
    await updateCreneau(z.string().uuid().parse(id), z.string().uuid().parse(cid), Patch.parse(await req.json()));
    return NextResponse.json({ ok: true });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Données invalides." }, { status: 400 });
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}

export async function DELETE(req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id, cid } = await ctx.params;
    const force = new URL(req.url).searchParams.get("force") === "1";
    const retires = await deleteCreneau(z.string().uuid().parse(id), z.string().uuid().parse(cid), force);
    return NextResponse.json({ ok: true, retires });
  } catch (e) {
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}
