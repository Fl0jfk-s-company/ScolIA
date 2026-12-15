import { NextResponse, type NextRequest } from "next/server";
import { getAppSession } from "@/app/lib/app-session";
import { resolveActiveSupervision } from "@/app/lib/supervision";
import { INTRANET_ROLE_OPTIONS } from "@/app/lib/intranet-roles";
import { parisDateKey } from "@/app/lib/paris-time";
import { listAnniversairesDesJours, listAnniversairesDuJour } from "@/app/lib/anniversaires";
import { canSeeEleveAnniversaires } from "@/app/lib/anniversaires-date";
import { requireTenantId } from "@/app/lib/tenant-scope";

export const dynamic = "force-dynamic";

const NON_INTERNES = new Set(["parent", "eleve"]);
const INTERNES = new Set([
  ...INTRANET_ROLE_OPTIONS.map((r) => r.slug).filter((s) => !NON_INTERNES.has(s)),
  "master",
]);

const headers = { "Cache-Control": "no-store" };

/** 7 jours consécutifs à partir de `start` (YYYY-MM-DD valide), sinon null. */
function weekKeys(start: string | null): string[] | null {
  const m = start ? /^(\d{4})-(\d{2})-(\d{2})$/.exec(start) : null;
  if (!m) return null;
  const base = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3]), 12));
  if (base.toISOString().slice(0, 10) !== start) return null;
  return Array.from({ length: 7 }, (_, i) =>
    new Date(base.getTime() + i * 86_400_000).toISOString().slice(0, 10),
  );
}

export async function GET(request: NextRequest) {
  try {
    const session = await getAppSession();
    if (!session) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 401, headers });
    }
    const user = session.user;
    const supervision = await resolveActiveSupervision({ actorUserId: user.id });
    if (supervision) {
      return NextResponse.json({ error: "Indisponible en supervision." }, { status: 403, headers });
    }
    if (!user.roles.some((r) => INTERNES.has(r)) || !user.etablissementId) {
      return NextResponse.json({ error: "Accès refusé." }, { status: 403, headers });
    }
    // L'établissement de l'adresse consultée doit être celui du compte (fail-closed).
    const tenant = await requireTenantId();
    if (!tenant.ok) return tenant.response;
    if (tenant.ctx.etablissementId !== user.etablissementId) {
      return NextResponse.json({ error: "Accès refusé." }, { status: 403, headers });
    }
    const todayKey = parisDateKey(new Date());
    const includeEleves = canSeeEleveAnniversaires(user.roles);
    // ?semaine=YYYY-MM-DD : anniversaires des 7 jours à partir de cette date (feuille de semaine).
    const semaine = request.nextUrl.searchParams.get("semaine");
    if (semaine !== null) {
      const days = weekKeys(semaine);
      if (!days) {
        return NextResponse.json({ error: "Semaine invalide." }, { status: 400, headers });
      }
      const jours = await listAnniversairesDesJours(user.etablissementId, days, { includeEleves });
      return NextResponse.json({ todayKey, jours }, { headers });
    }
    const data = await listAnniversairesDuJour(user.etablissementId, todayKey, {
      includeEleves,
    });
    return NextResponse.json({ todayKey, ...data }, { headers });
  } catch (error) {
    console.error("[api/anniversaires]", error instanceof Error ? error.name : "error");
    return NextResponse.json({ error: "Service indisponible." }, { status: 503, headers });
  }
}
