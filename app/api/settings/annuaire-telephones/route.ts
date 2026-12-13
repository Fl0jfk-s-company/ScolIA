import { NextResponse } from "next/server";
import { requireModule } from "@/app/lib/intranet-auth";
import { requireTenantId } from "@/app/lib/tenant-scope";
import { writeDataAccessAudit } from "@/app/lib/data-access-audit";
import {
  chargerAnnuaire,
  enregistrerAnnuaire,
  listerComptesPersonnel,
} from "@/app/lib/annuaire-appel-store";

/**
 * Paramètres → Annuaire téléphonique (« Qui appeler ? »). Administrateurs seulement.
 * GET renvoie aussi les comptes du personnel, pour lier chaque fiche à une personne.
 */

export const dynamic = "force-dynamic";

const headers = { "Cache-Control": "no-store" };

export async function GET(req: Request) {
  const gate = await requireModule("admin-settings");
  if (!gate.ok) return gate.response;
  const tenant = await requireTenantId();
  if (!tenant.ok) return tenant.response;
  try {
    const [entrees, comptes] = await Promise.all([
      chargerAnnuaire(),
      listerComptesPersonnel(tenant.ctx.etablissementId).catch((e) => {
        console.error("[settings/annuaire-telephones] comptes", (e as Error)?.name);
        return [];
      }),
    ]);
    await writeDataAccessAudit({
      etablissementId: tenant.ctx.etablissementId,
      userId: tenant.ctx.authUserId,
      resourceType: "members",
      action: "list",
      req,
      metadata: { count: comptes.length, source: "annuaire-telephones" },
    }).catch(() => {});
    return NextResponse.json({ entrees, comptes }, { headers });
  } catch (e) {
    console.error("[settings/annuaire-telephones] GET", (e as Error)?.name);
    return NextResponse.json({ error: "Chargement impossible." }, { status: 503, headers });
  }
}

export async function PUT(req: Request) {
  const gate = await requireModule("admin-settings");
  if (!gate.ok) return gate.response;
  const tenant = await requireTenantId();
  if (!tenant.ok) return tenant.response;
  const body = (await req.json().catch(() => null)) as { entrees?: unknown } | null;
  if (!body || !Array.isArray(body.entrees)) {
    return NextResponse.json({ error: "Liste invalide." }, { status: 400, headers });
  }
  try {
    const entrees = await enregistrerAnnuaire(body.entrees);
    return NextResponse.json({ success: true, entrees }, { headers });
  } catch (e) {
    console.error("[settings/annuaire-telephones] PUT", (e as Error)?.name);
    return NextResponse.json({ error: "Enregistrement impossible." }, { status: 503, headers });
  }
}
