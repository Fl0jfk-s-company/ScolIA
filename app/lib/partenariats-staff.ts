import "server-only";

import { listDirectoryMembers } from "@/app/lib/directory-members";
import { parseNotifyEmails } from "@/app/lib/partenariats-types";

const FAMILY_ROLES = new Set(["parent", "eleve"]);

export type PartenariatStaffMember = {
  externalUserId: string;
  email: string;
  firstName?: string;
  lastName?: string;
  displayName?: string;
};

/** Personnel et professeurs ayant un compte ScolIA actif (comptes famille exclus). */
export async function listPartenariatStaff(): Promise<PartenariatStaffMember[]> {
  const rows = await listDirectoryMembers();
  return rows
    .filter((u) => u.externalUserId && !u.pending && u.email)
    .filter((u) => u.roles.some((r) => !FAMILY_ROLES.has(r)))
    .map((u) => ({
      externalUserId: u.externalUserId,
      email: u.email,
      firstName: u.firstName,
      lastName: u.lastName,
      displayName: u.displayName,
    }));
}

/**
 * Ne garde que les adresses du personnel ScolIA : jamais de destinataire extérieur
 * pour les alertes d’inscription (elles contiennent des données d’élèves).
 */
export async function keepStaffNotifyEmails(raw: string | null | undefined): Promise<string[]> {
  const wanted = parseNotifyEmails(raw);
  if (wanted.length === 0) return [];
  const staff = new Set((await listPartenariatStaff()).map((m) => m.email.trim().toLowerCase()));
  return wanted.filter((e) => staff.has(e.toLowerCase()));
}
