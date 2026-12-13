import "server-only";

import { NextResponse } from "next/server";
import { requireAppUser } from "@/app/lib/app-session";
import { requireTenantId } from "@/app/lib/tenant-scope";
import { isRemplacementsGestionnaire } from "@/app/lib/remplacements-db";

export type RemplacementsActor = {
  /** Identifiant « métier » (externalUserId) : clé des destinataires et de la gestionnaire. */
  userId: string;
  authUserId: string;
  etablissementId: string;
  email: string;
  displayName: string;
  isAdmin: boolean;
  isGestionnaire: boolean;
};

type Gate = { ok: true; actor: RemplacementsActor } | { ok: false; response: NextResponse };

const NO_STORE = { "Cache-Control": "no-store" };

function deny(error: string, status: number): { ok: false; response: NextResponse } {
  return { ok: false, response: NextResponse.json({ error }, { status, headers: NO_STORE }) };
}

/**
 * Garde des routes staff du module Remplacements.
 * - "staff" : gestionnaire désignée OU admin d'organisation.
 * - "admin" : admin d'organisation seulement (désignation, expéditeur SMS, activation).
 * Session, établissement (cloisonnement tenant) et droits sont vérifiés côté serveur.
 */
export async function requireRemplacementsAccess(level: "staff" | "admin" = "staff"): Promise<Gate> {
  const appUser = await requireAppUser();
  if (!appUser.ok) {
    return appUser.reason === "unauthorized"
      ? deny("Non autorisé.", 401)
      : deny("Authentification temporairement indisponible.", 503);
  }
  const tenant = await requireTenantId();
  if (!tenant.ok) return { ok: false, response: tenant.response };
  const u = appUser.user;
  const userId = u.externalUserId || u.businessUserId;
  const isAdmin = Boolean(u.orgAdmin);
  const isGestionnaire = await isRemplacementsGestionnaire(userId);
  if (level === "admin" ? !isAdmin : !isAdmin && !isGestionnaire) {
    return deny(
      level === "admin"
        ? "Réservé aux administrateurs."
        : "Réservé à la gestionnaire des remplacements ou aux administrateurs.",
      403,
    );
  }
  const displayName = u.name?.trim() || `${u.firstName ?? ""} ${u.lastName ?? ""}`.trim() || u.email;
  return {
    ok: true,
    actor: {
      userId,
      authUserId: u.id,
      etablissementId: tenant.ctx.etablissementId,
      email: u.email,
      displayName,
      isAdmin,
      isGestionnaire,
    },
  };
}

export const REMPLACEMENTS_NO_STORE = NO_STORE;

export function jsonError(error: string, status = 400): NextResponse {
  return NextResponse.json({ error }, { status, headers: NO_STORE });
}
