import { NextResponse } from "next/server";
import { z } from "zod";
import { requireRemplacementsAccess, jsonError, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { listDirectoryMembers } from "@/app/lib/directory-members";
import { listDestinataires, publicRemplacementError, upsertDestinataire } from "@/app/lib/remplacements-db";
import { toDestinataireDto } from "@/app/lib/remplacements-dto";

export const dynamic = "force-dynamic";

export async function GET() {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const rows = await listDestinataires({ includeInactifs: true });
    return NextResponse.json({ destinataires: rows.map(toDestinataireDto) }, { headers: NO_STORE });
  } catch (e) {
    console.error("[remplacements/destinataires GET]", e instanceof Error ? e.message : "erreur");
    return jsonError("Chargement impossible.", 500);
  }
}

const Body = z.object({ userId: z.string().min(1).max(200), phoneMobile: z.string().max(40).nullable().optional() });

export async function POST(req: Request) {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const body = Body.parse(await req.json());
    const membre = (await listDirectoryMembers()).find((m) => m.externalUserId === body.userId && !m.pending);
    if (!membre) return jsonError("Cette personne n'est pas dans l'annuaire de l'établissement.", 404);
    const dest = await upsertDestinataire({
      userId: membre.externalUserId,
      displayName: membre.displayName?.trim() || `${membre.firstName ?? ""} ${membre.lastName ?? ""}`.trim() || membre.email,
      email: membre.email,
      phoneMobile: body.phoneMobile ?? null,
      actif: true,
    });
    return NextResponse.json({ destinataire: toDestinataireDto(dest) }, { headers: NO_STORE });
  } catch (e) {
    if (e instanceof z.ZodError) return jsonError("Données invalides.");
    console.error("[remplacements/destinataires POST]", e instanceof Error ? e.message : "erreur");
    return jsonError(publicRemplacementError(e));
  }
}
