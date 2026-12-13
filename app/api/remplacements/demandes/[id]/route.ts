import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { getDemandeDetail, RemplacementError } from "@/app/lib/remplacements-db";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ id: string }> };

export async function GET(_req: Request, ctx: Ctx) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const id = z.string().uuid().safeParse((await ctx.params).id);
    if (!id.success) return jsonError("Demande introuvable.", 404);
    const demande = await getDemandeDetail(id.data);
    return NextResponse.json({ demande }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof RemplacementError) return jsonError(e.message, 404);
    console.error("[remplacements/demandes/id GET]", e instanceof Error ? e.message : "erreur");
    return jsonError("Chargement impossible.", 500);
  }
}
