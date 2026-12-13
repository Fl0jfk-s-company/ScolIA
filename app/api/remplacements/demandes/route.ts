import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { createDemande, listDemandes, publicRemplacementError } from "@/app/lib/remplacements-db";
import { parisDateKey } from "@/app/lib/paris-time";

export const dynamic = "force-dynamic";

export async function GET(req: Request) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const periode = new URL(req.url).searchParams.get("periode") === "passees" ? "passees" : "avenir";
    const today = parisDateKey(new Date());
    const all = await listDemandes(periode === "avenir" ? { depuis: today } : {});
    const demandes = periode === "avenir" ? all : all.filter((d) => d.date < today);
    return NextResponse.json({ demandes }, { headers: NO_STORE });
  } catch (e) {
    console.error("[remplacements/demandes GET]", e instanceof Error ? e.message : "erreur");
    return jsonError("Chargement impossible.", 500);
  }
}

const Body = z.object({
  date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/),
  remplaceLabel: z.string().max(200).optional(),
  note: z.string().max(2000).optional(),
  deadline: z.string().max(40).nullable().optional(),
  creneaux: z
    .array(
      z.object({
        debut: z.string().max(5),
        fin: z.string().max(5),
        mission: z.string().max(300).optional(),
        lieu: z.string().max(200).optional(),
      }),
    )
    .max(50),
});

export async function POST(req: Request) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const body = Body.parse(await req.json());
    const r = await createDemande(body, gate.actor.userId);
    return NextResponse.json({ id: r.id }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return jsonError("Données invalides.");
    console.error("[remplacements/demandes POST]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e));
  }
}
