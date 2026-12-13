import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { publicRemplacementError, upsertReglages } from "@/app/lib/remplacements-db";
import { loadReglagesView } from "@/app/lib/remplacements-reglages-view";

export const dynamic = "force-dynamic";

const Body = z
  .object({
    gestionnaireUserId: z.string().max(200).nullable().optional(),
    smsExpediteur: z.string().max(40).optional(),
    smsActif: z.boolean().optional(),
    smsModeEssai: z.boolean().optional(),
  })
  .strict();

export async function PUT(req: Request) {
  const gate = await requireRemplacementsAccess("admin");
  if (!gate.ok) return gate.response;
  try {
    const body = Body.parse(await req.json());
    await upsertReglages(body, gate.actor.userId);
    return NextResponse.json(await loadReglagesView(), { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return jsonError("Données invalides.");
    console.error("[remplacements/reglages]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e));
  }
}
