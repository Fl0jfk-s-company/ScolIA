import { NextResponse } from "next/server";
import { z } from "zod";
import { requireDomainPlanningSettingsAdmin } from "@/app/lib/domain-planning-auth";
import { staffRemoveChoix } from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ id: string; choixId: string }> };

/** Un adulte retire un élève d'un créneau (sa validation est levée). */
export async function DELETE(_req: Request, ctx: Ctx) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const { id, choixId } = await ctx.params;
    await staffRemoveChoix(z.string().uuid().parse(id), z.string().uuid().parse(choixId), gate.ctx.userId);
    return NextResponse.json({ ok: true });
  } catch (e) {
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}
