import { NextResponse } from "next/server";
import { z } from "zod";
import { requireDomainPlanningSettingsAdmin } from "@/app/lib/domain-planning-auth";
import { createCampagne, listCampagnes, listClassesActives } from "@/app/lib/spe-choix-db";

export const dynamic = "force-dynamic";

export async function GET() {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const [campagnes, classes] = await Promise.all([listCampagnes(), listClassesActives()]);
    return NextResponse.json({ campagnes, classes });
  } catch (e) {
    console.error("[spe-choix GET]", e);
    return NextResponse.json({ error: "Chargement impossible." }, { status: 500 });
  }
}

const Body = z.object({
  title: z.string().min(1).max(200),
  description: z.string().max(2000).optional(),
  classes: z.array(z.string().max(40)).max(60).optional(),
  minChoix: z.number().int().min(1).max(20).optional(),
  maxChoix: z.number().int().min(1).max(20).optional(),
  deadline: z.string().nullable().optional(),
  eventDate: z.string().regex(/^\d{4}-\d{2}-\d{2}$/).nullable().optional(),
});

export async function POST(req: Request) {
  const gate = await requireDomainPlanningSettingsAdmin();
  if (!gate.ok) return gate.response;
  try {
    const body = Body.parse(await req.json());
    return NextResponse.json({ campagne: await createCampagne(body) });
  } catch (e) {
    if (e instanceof z.ZodError) return NextResponse.json({ error: "Données invalides." }, { status: 400 });
    return NextResponse.json({ error: e instanceof Error ? e.message : "Erreur." }, { status: 400 });
  }
}
