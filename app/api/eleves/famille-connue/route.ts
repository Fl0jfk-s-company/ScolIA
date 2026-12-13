import { NextResponse } from "next/server";
import { requireAuth } from "@/app/lib/intranet-auth";
import { resolveCurrentEtablissementId } from "@/app/lib/ent-core-db";
import { getAppSession } from "@/app/lib/intranet-session";
import { canManageElevePreinscriptions } from "@/app/lib/eleve-dossier-scope";
import { listUserRolesFromDb } from "@/app/lib/auth-roles-db";
import { findFoyersByParentEmails } from "@/app/lib/foyer-fratrie";

export const runtime = "nodejs";

/**
 * Formulaire « Créer un dossier » : les e-mails parents saisis appartiennent-ils
 * déjà à une famille (foyer) ? Mêmes droits que la création d'un dossier.
 * E-mails dans le corps (jamais dans l'URL).
 */
export async function POST(req: Request) {
  const gate = await requireAuth();
  if (!gate.ok) return gate.response;
  const session = await getAppSession();
  if (!session?.user) return NextResponse.json({ error: "Non authentifié." }, { status: 401 });
  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) return NextResponse.json({ error: "Établissement introuvable." }, { status: 400 });
  const roles =
    session.user.roles.length > 0 ? session.user.roles : await listUserRolesFromDb(session.user.id, etabId);
  if (
    !canManageElevePreinscriptions({
      roles,
      orgAdmin: session.user.orgAdmin,
      platformAdmin: session.user.platformAdmin,
    })
  ) {
    return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
  }
  try {
    const body = (await req.json().catch(() => ({}))) as { emails?: unknown };
    const emails = Array.isArray(body.emails) ? body.emails.map((e) => String(e ?? "")).slice(0, 4) : [];
    const familles = await findFoyersByParentEmails({ etablissementId: etabId, emails });
    return NextResponse.json({ familles });
  } catch (err) {
    const code = (err as { code?: unknown } | null)?.code;
    console.error("[eleves/famille-connue]", typeof code === "string" ? code : err instanceof Error ? err.name : "error");
    return NextResponse.json({ error: "Erreur serveur." }, { status: 500 });
  }
}
