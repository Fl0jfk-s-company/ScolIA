/**
 * Qui peut voir une convention depuis l'intranet, et ce qu'il en reçoit.
 *
 * - personnel : selon son périmètre (voir `conventionVisibleToUser`) ;
 * - parent : uniquement les conventions de ses enfants, sans aucun lien de signature,
 *   coordonnée de l'autre responsable ni donnée interne.
 *
 * Les liens et codes de signature permettent de signer à la place de quelqu'un : seuls
 * le secrétariat et la direction les reçoivent, les autres uniquement le leur.
 */
import { canReviewPreconvention } from "@/app/lib/stage-access";
import { redactConventionForPublicStudent } from "@/app/lib/stage-contacts-mask";
import { isParentStageSignerRole, type StageConvention } from "@/app/lib/stage-types";

/** Rôles du personnel admis sur les listes de stages (le rôle parent n'en fait pas partie). */
const STAFF_PRESENCE_ROLES = ["administratif", "professeur", "surveillant", "cpe", "accueil"];

export function canViewStagePresence(roles: string[]): boolean {
  return canReviewPreconvention(roles) || roles.some((r) => STAFF_PRESENCE_ROLES.includes(r));
}

const SCHOOL_SIGNER_ROLES = ["professeur_referent", "professeur_principal", "direction", "administratif"];

export type StageChild = {
  nom: string;
  prenom: string;
  classe: string | null;
  ine: string | null;
};

function plain(value: string | null | undefined): string {
  return String(value ?? "")
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]/g, "");
}

/**
 * La convention concerne-t-elle l'un de ces enfants ?
 * L'INE rattaché par l'établissement fait foi ; sans lui : prénom, nom et classe.
 * Les adresses saisies dans la préconvention ne donnent aucun droit.
 */
export function conventionBelongsToChildren(
  convention: StageConvention,
  children: StageChild[],
): boolean {
  const matchedIne = plain(convention.ocrMeta?.matchedEleveIne);
  const { firstName, lastName, className } = convention.student;
  return children.some((child) => {
    const childIne = plain(child.ine);
    // Un homonyme sans INE n'hérite pas d'une convention rattachée à un INE précis.
    if (matchedIne) return childIne === matchedIne;
    return (
      Boolean(plain(firstName) && plain(lastName) && plain(className)) &&
      plain(child.prenom) === plain(firstName) &&
      plain(child.nom) === plain(lastName) &&
      plain(child.classe) === plain(className)
    );
  });
}

export function redactConventionForParent(convention: StageConvention): StageConvention {
  const redacted = redactConventionForPublicStudent(convention);
  return {
    ...redacted,
    studentAccessToken: undefined,
    parentEmailVerification: undefined,
    createdBy: { role: redacted.createdBy?.role ?? "staff", name: "" },
    scheduleChangeRequest: undefined,
    tutorEmailChangeRequest: undefined,
    companyChangeRequest: undefined,
    eleveDossierFilingPending: undefined,
    oneDriveFilingPending: undefined,
    signatures: redacted.signatures.map((s) => ({
      ...s,
      signedBy: isParentStageSignerRole(s.role) ? undefined : s.signedBy,
      // Adresses du personnel : non communiquées aux familles (les responsables sont déjà masqués).
      signEmail: SCHOOL_SIGNER_ROLES.includes(s.role) ? undefined : s.signEmail,
      signaturePngS3Key: undefined,
      paperUploadS3Key: undefined,
      paperUploadFileName: undefined,
      reviewedBy: undefined,
      reviewNote: undefined,
      reviewedAt: undefined,
      signConfirmCodeSentAt: undefined,
    })),
  };
}

/** Personnel : inchangé pour le secrétariat / la direction, sans secrets pour les autres. */
export function conventionForStaff(convention: StageConvention, roles: string[]): StageConvention {
  if (canReviewPreconvention(roles)) return convention;
  return {
    ...convention,
    studentAccessToken: undefined,
    parentEmailVerification: undefined,
    signatures: convention.signatures.map((s) => ({
      ...s,
      signToken: undefined,
      signSecureCode: undefined,
      signConfirmCode: undefined,
      // Document en attente de vérification : réservé à ceux qui le vérifient.
      paperSubmission: undefined,
    })),
  };
}

/** Liens de signature en attente que cet utilisateur a le droit de recevoir. */
export function stageSignLinksForViewer(
  convention: StageConvention,
  roles: string[],
  userEmail: string,
) {
  const reviewer = canReviewPreconvention(roles);
  const email = userEmail.trim().toLowerCase();
  return convention.signatures
    .filter((s) => s.signToken && s.status === "en_attente")
    .filter((s) => reviewer || (Boolean(email) && s.signEmail?.trim().toLowerCase() === email))
    .map((s) => ({
      role: s.role,
      label: s.label,
      email: s.signEmail,
      link: `/stages/signer?token=${encodeURIComponent(s.signToken!)}`,
    }));
}
