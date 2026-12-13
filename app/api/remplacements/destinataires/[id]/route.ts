import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import {
  desactiverDestinataire,
  listDestinataires,
  publicRemplacementError,
  upsertDestinataire,
} from "@/app/lib/remplacements-db";
import { toDestinataireDto } from "@/app/lib/remplacements-dto";

export const dynamic = "force-dynamic";
type Ctx = { params: Promise<{ id: string }> };

const Id = z.string().uuid();
const Body = z
  .object({ phoneMobile: z.string().max(40).nullable().optional(), actif: z.boolean().optional() })
  .strict();

export async function PATCH(req: Request, ctx: Ctx) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const id = Id.safeParse((await ctx.params).id);
    if (!id.success) return jsonError("Personne introuvable.", 404);
    const body = Body.parse(await req.json());
    const cur = (await listDestinataires({ includeInactifs: true })).find((d) => d.id === id.data);
    if (!cur) return jsonError("Personne introuvable.", 404);
    const dest = await upsertDestinataire({
      userId: cur.userId,
      displayName: cur.displayName,
      email: cur.email,
      phoneMobile: body.phoneMobile === undefined ? cur.phoneMobile : body.phoneMobile,
      actif: body.actif ?? cur.actif,
    });
    return NextResponse.json({ destinataire: toDestinataireDto(dest) }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return jsonError("Données invalides.");
    console.error("[remplacements/destinataires PATCH]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e));
  }
}

export async function DELETE(_req: Request, ctx: Ctx) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const id = Id.safeParse((await ctx.params).id);
    if (!id.success) return jsonError("Personne introuvable.", 404);
    await desactiverDestinataire(id.data);
    return NextResponse.json({ ok: true }, { headers: NO_STORE });
  } catch (e) {
    console.error("[remplacements/destinataires DELETE]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e));
  }
}
