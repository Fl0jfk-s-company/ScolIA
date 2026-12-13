import "server-only";

import { listDirectoryMembers } from "@/app/lib/directory-members";
import { getReglages } from "@/app/lib/remplacements-db";

export type ReglagesView = {
  gestionnaireUserId: string | null;
  gestionnaireNom: string | null;
  smsExpediteur: string | null;
  smsActif: boolean;
  smsModeEssai: boolean;
};

/** Réglages tels que renvoyés à l'écran (nom de la gestionnaire résolu depuis l'annuaire). */
export async function loadReglagesView(): Promise<ReglagesView> {
  const r = await getReglages();
  let nom: string | null = null;
  if (r.gestionnaireUserId) {
    const members = await listDirectoryMembers();
    const m = members.find((x) => x.externalUserId === r.gestionnaireUserId || x.userId === r.gestionnaireUserId);
    nom = m ? m.displayName?.trim() || m.email : null;
  }
  return {
    gestionnaireUserId: r.gestionnaireUserId,
    gestionnaireNom: nom,
    smsExpediteur: r.smsExpediteur || null,
    smsActif: r.smsActif,
    smsModeEssai: r.smsModeEssai,
  };
}
