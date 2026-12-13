import { NextResponse } from "next/server";
import { requireAuth } from "@/app/lib/intranet-auth";
import { resolveCurrentEtablissementId } from "@/app/lib/ent-core-db";
import { getAppSession } from "@/app/lib/intranet-session";
import { canManageElevePreinscriptions } from "@/app/lib/eleve-dossier-scope";
import { recordEleveAccessAudit } from "@/app/lib/eleve-dossier-access";
import {
  createElevePreinscrit,
  MAX_PREINSCRIT_PARENTS,
  type PreinscritParentContact,
} from "@/app/lib/eleve-create-preinscrit";
import { listUserRolesFromDb } from "@/app/lib/auth-roles-db";

function parseParents(body: Record<string, unknown>): PreinscritParentContact[] {
  const raw = body.parents;
  if (Array.isArray(raw)) {
    return raw
      .slice(0, MAX_PREINSCRIT_PARENTS)
      .map((item) => {
        const o = (item && typeof item === "object" ? item : {}) as Record<string, unknown>;
        return {
          firstName: o.firstName != null ? String(o.firstName) : null,
          lastName: o.lastName != null ? String(o.lastName) : null,
          email: o.email != null ? String(o.email) : null,
          phone: o.phone != null ? String(o.phone) : null,
        };
      });
  }
  return [
    {
      firstName: body.parentFirstName ? String(body.parentFirstName) : null,
      lastName: body.parentLastName ? String(body.parentLastName) : null,
      email: body.parentEmail ? String(body.parentEmail) : null,
      phone: body.parentPhone ? String(body.parentPhone) : null,
    },
  ];
}

/** Nouvelle famille : parent 1 complet (prénom, nom, téléphone) ; tout parent avec e-mail a prénom + nom. */
function nouvelleFamilleChampsManquants(parents: PreinscritParentContact[]): string | null {
  const t = (v: string | null | undefined) => String(v || "").trim();
  const p1 = parents[0];
  if (!p1 || !t(p1.firstName) || !t(p1.lastName) || !t(p1.phone)) {
    return "Famille non reconnue : prénom, nom et téléphone du parent 1 requis.";
  }
  for (let i = 1; i < parents.length; i++) {
    const p = parents[i]!;
    if (t(p.email) && (!t(p.firstName) || !t(p.lastName))) {
      return `Parent ${i + 1} : prénom et nom requis avec l’e-mail.`;
    }
  }
  return null;
}

/**
 * Création manuelle d’un dossier élève `preinscrit`
 * (identité élève + jusqu’à 4 contacts foyer pour matching RDV inscription).
 */
export async function POST(req: Request) {
  const gate = await requireAuth();
  if (!gate.ok) return gate.response;

  const session = await getAppSession();
  if (!session?.user) {
    return NextResponse.json({ error: "Non authentifié." }, { status: 401 });
  }

  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) {
    return NextResponse.json({ error: "Établissement introuvable." }, { status: 400 });
  }

  const roles =
    session.user.roles.length > 0
      ? session.user.roles
      : await listUserRolesFromDb(session.user.id, etabId);

  if (
    !canManageElevePreinscriptions({
      roles,
      orgAdmin: session.user.orgAdmin,
      platformAdmin: session.user.platformAdmin,
    })
  ) {
    return NextResponse.json(
      { error: "Création réservée à la direction, l’admin et l’administratif." },
      { status: 403 },
    );
  }

  const body = (await req.json()) as Record<string, unknown>;
  try {
    const parents = parseParents(body);
    const existingFoyerId = String(body.foyerId || "").trim() || null;
    if (!existingFoyerId) {
      // Famille inconnue : on crée le foyer, il faut savoir qui sont les parents.
      const manque = nouvelleFamilleChampsManquants(parents);
      if (manque) return NextResponse.json({ error: manque }, { status: 400 });
    }
    if (existingFoyerId) {
      const { foyerMatchesParentEmails } = await import("@/app/lib/foyer-fratrie");
      const ok =
        /^[0-9a-f-]{36}$/i.test(existingFoyerId) &&
        (await foyerMatchesParentEmails({
          etablissementId: etabId,
          foyerId: existingFoyerId,
          emails: parents.map((p) => p.email),
        }));
      if (!ok) {
        return NextResponse.json(
          { error: "Ce foyer ne partage aucun e-mail avec les parents saisis." },
          { status: 400 },
        );
      }
    }
    const created = await createElevePreinscrit({
      etablissementId: etabId,
      nom: String(body.nom || ""),
      prenom: String(body.prenom || ""),
      parents,
      classe: body.classe ? String(body.classe) : null,
      siteId: body.siteId ? String(body.siteId) : null,
      sourcePrefix: "manuel",
      existingFoyerId,
    });

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: session.user.id,
      resourceType: "eleve",
      resourceId: created.id,
      eleveId: created.id,
      action: "create",
      metadata: {
        source: "manuel",
        status: "preinscrit",
        foyerExistant: Boolean(existingFoyerId),
        parentCount: parents.filter(
          (p) =>
            String(p.email || "").trim() ||
            String(p.phone || "").trim() ||
            String(p.firstName || "").trim() ||
            String(p.lastName || "").trim(),
        ).length,
      },
    });

    return NextResponse.json({
      success: true,
      eleve: created,
      dossierUrl: `/eleves/dossier/${created.id}`,
      inscriptionDocsUrl: `/eleves/dossier/${created.id}/inscription`,
    });
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    const status = /requis|invalide/i.test(msg) ? 400 : 500;
    return NextResponse.json({ error: msg }, { status });
  }
}
