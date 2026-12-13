/** Module Stages — offres parents, préconventions élèves, conventions multi-signatures. */

export const STAGE_S3 = {
  offersIndex: "stages/offers-index.json",
  conventionsIndex: "stages/conventions-index.json",
  offer: (id: string) => `stages/offers/${id}.json`,
  convention: (id: string) => `stages/conventions/${id}.json`,
  conventionUpload: (conventionId: string, safeFileName: string) =>
    `stages/uploads/${conventionId}/${safeFileName}`,
  signToken: (token: string) => `stages/sign-tokens/${token}.json`,
  signCodeLookup: (email: string, code: string) =>
    `stages/sign-code-lookup/${email.toLowerCase().replace(/[^a-z0-9@._-]/g, "_")}_${code}.json`,
  studentToken: (token: string) => `stages/student-tokens/${token}.json`,
  offerCandidatureToken: (token: string) => `stages/offer-candidature-tokens/${token}.json`,
  offerApplications: (offerId: string) => `stages/offer-applications/${offerId}.json`,
  referentsConfig: (schoolYear: string) => `stages/referents/${schoolYear}.json`,
  periodsConfig: (schoolYear: string) => `stages/periods/${schoolYear}.json`,
  /** Contraintes horaires / jours / plafonds / périodes bloquées. */
  constraintsConfig: (schoolYear: string) => `stages/constraints/${schoolYear}.json`,
  /** CPE / restauration : visu stages par classe ou élève. */
  watchersConfig: (schoolYear: string) => `stages/watchers/${schoolYear}.json`,
  /** Challenge OTP connexion préconvention (courte durée). */
  identityOtpChallenge: (challengeId: string) => `stages/identity-otp/${challengeId}.json`,
  /** Choix des destinataires OTP (adresses masquées, courte durée). */
  identityRecipientChoice: (sessionId: string) =>
    `stages/identity-recipient-choice/${sessionId}.json`,
  /** Preuve d'identité post-OTP (session courte pour create / reprise appareil). */
  identityProof: (proofToken: string) => `stages/identity-proof/${proofToken}.json`,
  referentSignature: (externalUserId: string) => `signatures/users/${externalUserId}.png`,
  externalSignature: (conventionId: string, signatureId: string) =>
    `stages/signatures/external/${conventionId}/${signatureId}.png`,
  paperSignedUpload: (conventionId: string, signatureId: string, safeFileName: string) =>
    `stages/signatures/paper/${conventionId}/${signatureId}/${safeFileName}`,
} as const;

export type StageOfferKind = "pfmp" | "stage_observation" | "job_ete" | "autre";

export type StageOfferStatus = "pending" | "approved" | "rejected" | "filled" | "archived";

export type StageOffer = {
  id: string;
  kind: StageOfferKind;
  status: StageOfferStatus;
  schoolYear: string;
  submittedBy: { externalUserId: string; displayName: string; email: string };
  companyName: string;
  companyAddress?: string;
  companySiret?: string;
  sector?: string;
  description: string;
  positionsCount: number;
  targetLevels: string[];
  periodStart?: string;
  periodEnd?: string;
  contactName: string;
  contactEmail: string;
  contactPhone?: string;
  reviewedAt?: string;
  reviewedBy?: string;
  reviewNote?: string;
  /** Lien public candidature élève (généré à la validation). */
  candidatureToken?: string;
  createdAt: string;
  updatedAt: string;
};

export type StageOfferApplication = {
  id: string;
  offerId: string;
  conventionId: string;
  studentFirstName: string;
  studentLastName: string;
  studentClassName: string;
  studentLevel: string;
  createdAt: string;
};

export type StageOfferCandidatureTokenRef = {
  offerId: string;
  createdAt: string;
};

export type StageScheduleMode = "uniform_week" | "per_day";

/** 1 = lundi … 6 = samedi (ISO) */
export type StageWeekday = 1 | 2 | 3 | 4 | 5 | 6;

export type StageDaySlot = {
  /** Date ISO (mode per_day) ou absent si mode uniforme */
  date?: string;
  /** Jour de la semaine (mode uniform_week) */
  weekday?: StageWeekday;
  /** Null / vide = ne travaille pas le matin (si pause midi). */
  morningStart?: string | null;
  morningEnd?: string | null;
  /** Null / vide = ne travaille pas l'après-midi (si pause midi). */
  afternoonStart?: string | null;
  afternoonEnd?: string | null;
  /**
   * Si false : une seule plage (morningStart–morningEnd ou fullDay).
   * Si true : matin et/ou après-midi — au moins une demi-journée obligatoire.
   */
  hasLunchBreak: boolean;
  fullDayStart?: string | null;
  fullDayEnd?: string | null;
};

export type StageSchedule = {
  mode: StageScheduleMode;
  periodStart: string;
  periodEnd: string;
  days: StageDaySlot[];
  /**
   * Jours de présence dans la semaine (1=lun … 6=sam).
   * Conservé même si la période ne contient pas encore ce jour-là.
   */
  presenceWeekdays?: StageWeekday[];
};

export type StageInternshipKind = "pfmp" | "stage_observation" | "job_ete" | "autre";

export type StageConventionStatus =
  | "draft"
  | "preconvention_submitted"
  | "admin_review"
  | "admin_rejected"
  | "convention_deposited"
  | "convention_ready"
  | "signatures_pending"
  | "signed"
  | "cancelled"
  | "archived";

export type StageSignerRole =
  | "eleve"
  | "parent"
  | "parent_2"
  | "tuteur_entreprise"
  | "rh_entreprise"
  | "professeur_referent"
  | "professeur_principal"
  | "direction"
  | "administratif";

export type StageSignatureStatus = "en_attente" | "signe" | "refuse";

/** Mode de signature choisi par le signataire externe (parent, entreprise). */
export type StageSignMethod = "code_confirm" | "touch" | "paper_upload";

/** Message du mini-chat convention (lien signature / intranet). */
export type StageDiscussionMessage = {
  id: string;
  at: string;
  authorRole: StageSignerRole | "secretariat";
  authorLabel: string;
  body: string;
};

/** Rôles autorisés à participer au fil via le lien de signature. */
export const STAGE_DISCUSSION_LINK_ROLES: StageSignerRole[] = [
  "direction",
  "parent",
  "parent_2",
  "tuteur_entreprise",
  "rh_entreprise",
  "professeur_referent",
  "professeur_principal",
];

/** Rôles autorisés à demander un avenant via le lien de signature. */
export const STAGE_AMENDMENT_LINK_ROLES: StageSignerRole[] = [
  "direction",
  "parent",
  "parent_2",
  "tuteur_entreprise",
  "rh_entreprise",
  "professeur_referent",
  "professeur_principal",
];

/** Validation administrative d'une signature soumise. */
export type StageSignatureReviewStatus = "pending" | "accepted" | "rejected";

/** Document signé sur papier reçu et en attente de vérification par l'établissement. */
export type StagePaperSubmission = {
  id: string;
  /** PDF assemblé (et allégé) à vérifier puis à ajouter à la convention. */
  s3Key: string;
  /** Fichiers conservés tels que reçus. */
  originalS3Keys: string[];
  /** E-mail brut, pour une réponse par e-mail. */
  emailS3Key?: string;
  emailMessageId?: string;
  fileName: string;
  receivedAt: string;
  channel: "web" | "email";
  signerName?: string;
  fromEmail?: string;
  /** Version de la convention en cours à la réception (référence du lien de signature). */
  versionCode: string;
};

export type StageSignature = {
  id: string;
  role: StageSignerRole;
  label: string;
  status: StageSignatureStatus;
  signToken?: string;
  /**
   * Ancien code d'accès au lien (legacy). Le code de confirmation
   * « Code e-mail » est désormais dans `signConfirmCode`.
   */
  signSecureCode?: string;
  /** OTP envoyé quand le signataire choisit « Code e-mail » puis Valider. */
  signConfirmCode?: string;
  signConfirmCodeSentAt?: string;
  signEmail?: string;
  signSentAt?: string;
  signedAt?: string;
  signedBy?: string;
  signMethod?: StageSignMethod;
  /** Paraphe dessiné (PNG) pour parents / entreprises. */
  signaturePngS3Key?: string;
  /** PDF signé papier déposé par le signataire. */
  paperUploadS3Key?: string;
  paperUploadFileName?: string;
  paperSubmission?: StagePaperSubmission;
  /** Exemplaire papier validé, ajouté à la suite de la convention. */
  paperAppended?: boolean;
  reviewStatus?: StageSignatureReviewStatus;
  reviewNote?: string;
  reviewedAt?: string;
  reviewedBy?: string;
};

export type StageSignCodeLookupRef = {
  token: string;
  conventionId: string;
  signatureId: string;
  createdAt: string;
};

export type StageStudentInfo = {
  firstName: string;
  lastName: string;
  className: string;
  level: string;
  /**
   * Date de naissance ISO (YYYY-MM-DD) — utilisée pour plafonds hebdo (&lt;15 ans / ≥15 ans)
   * et bornes horaires selon l'âge.
   */
  dateNaissance?: string;
  email?: string;
  /** Responsable légal 1 (obligatoire à la soumission). */
  parent1Email?: string;
  /**
   * Responsable légal 2 (optionnel). S'il est renseigné, il reçoit aussi l'invitation ;
   * une seule signature parent (1 ou 2) suffit pour clôturer.
   */
  parent2Email?: string;
  /** @deprecated Préférer parent1Email — conservé pour compatibilité. */
  parentEmail?: string;
};

export type StageCompanyInfo = {
  name: string;
  /** Rue / numéro (ligne d'adresse). */
  address: string;
  /** Code postal (ex. 76000). */
  postalCode?: string;
  /** Ville. */
  city?: string;
  siret?: string;
  activity: string;
  tutorName: string;
  tutorEmail: string;
  tutorPhone?: string;
  /**
   * Case « RH / signataire entreprise supplémentaire ».
   * Si true : prénom, nom et e-mail RH deviennent obligatoires pour pouvoir signer.
   */
  rhExtraSigner?: boolean;
  rhFirstName?: string;
  rhLastName?: string;
  rhEmail?: string;
};

/** Informations « entreprise » corrigibles après validation (hors tuteur / RH). */
export type StageCompanyDetails = Pick<
  StageCompanyInfo,
  "name" | "address" | "postalCode" | "city" | "siret" | "activity"
>;

/** Prénom + nom du RH supplémentaire (affichage PDF / fiche). */
export function stageCompanyRhDisplayName(
  company: Pick<StageCompanyInfo, "rhFirstName" | "rhLastName">,
): string {
  return [company.rhFirstName?.trim(), company.rhLastName?.trim()].filter(Boolean).join(" ");
}

/** L’élève / l’admin a demandé un signataire RH en plus du tuteur. */
export function stageCompanyWantsRhSigner(company: StageCompanyInfo): boolean {
  if (company.rhExtraSigner === false) return false;
  if (company.rhExtraSigner === true) return true;
  // Legacy : un champ RH déjà renseigné (ex. seul l’e-mail).
  return Boolean(
    company.rhEmail?.trim() ||
      company.rhFirstName?.trim() ||
      company.rhLastName?.trim(),
  );
}

/** Adresse entreprise complète pour affichage / PDF. */
export function formatCompanyAddress(company: Pick<StageCompanyInfo, "address" | "postalCode" | "city">): string {
  const street = company.address?.trim() || "";
  const zip = company.postalCode?.trim() || "";
  const city = company.city?.trim() || "";
  const locality = [zip, city].filter(Boolean).join(" ");
  return [street, locality].filter(Boolean).join(", ");
}

export type StageConvention = {
  id: string;
  schoolYear: string;
  status: StageConventionStatus;
  internshipKind: StageInternshipKind;
  student: StageStudentInfo;
  /** Jeton pour que l'élève complète sa préconvention sans compte */
  studentAccessToken?: string;
  offerId?: string;
  company: StageCompanyInfo;
  schedule: StageSchedule;
  /** Période officielle configurée (ex. PFMP 1, semaine 1). */
  stagePeriodId?: string;
  /** Libellé affiché pour ce stage (ex. « PFMP 1 », « Semaine 2 »). */
  stageLabel?: string;
  teacherReferent: { name: string; email: string; userId?: string };
  /** E-mail signataire responsable légal 1. */
  parentSignerEmail?: string;
  /** E-mail signataire responsable légal 2. */
  parent2SignerEmail?: string;
  /** Vérification OTP de l'e-mail parent1 avant soumission. */
  parentEmailVerification?: {
    email: string;
    code: string;
    sentAt: string;
    verifiedAt?: string;
  };
  /**
   * Demande élève de changement d'e-mail tuteur (signatures en cours).
   * Appliquée seulement après validation administrative.
   */
  tutorEmailChangeRequest?: {
    requestedEmail: string;
    previousEmail: string;
    requestedAt: string;
    note?: string;
  };
  /**
   * Demande d'avenant (dates / jours / horaires) via lien signature ou secrétariat.
   * Appliquée seulement après validation administrative — invalide alors toutes les signatures.
   */
  scheduleChangeRequest?: {
    requestedSchedule: StageSchedule;
    previousSchedule: StageSchedule;
    requestedAt: string;
    requestedByRole: StageSignerRole | "secretariat";
    requestedByLabel: string;
    note?: string;
    /** Origine de la demande (école vs partie via lien). */
    source?: "sign_link" | "staff";
  };
  /**
   * Correction des informations entreprise demandée par le tuteur / RH via son lien.
   * Appliquée après validation administrative — invalide alors toutes les signatures.
   */
  companyChangeRequest?: {
    requested: StageCompanyDetails;
    previous: StageCompanyDetails;
    requestedAt: string;
    requestedByRole: StageSignerRole;
    requestedByLabel: string;
    note?: string;
  };
  /**
   * Mini-fil de discussion (direction, RL, tuteur, prof référent, RH, secrétariat).
   * Accessible uniquement via le lien de signature (ou intranet stages).
   */
  discussion?: {
    messages: StageDiscussionMessage[];
  };
  adminReview?: {
    at: string;
    by: string;
    byName: string;
    approved: boolean;
    note?: string;
    /** Refus définitif (doublon, stage non recevable…) : dossier clos, rien à corriger. */
    refused?: boolean;
  };
  signatures: StageSignature[];
  createdAt: string;
  updatedAt: string;
  createdBy: { role: "eleve" | "parent" | "staff"; userId?: string; name: string };
  history: Array<{ at: string; by: string; action: string; note?: string }>;
  /** Dépôt OneDrive dossier élève (flux IAM / OCR). */
  oneDriveFiling?: {
    filedAt: string;
    filedBy: string;
    folderPath: string;
    fileName: string;
    matchedFolderName?: string;
  } | null;
  /** Dépôt auto dans le dossier élève ENT (tiroir scolaire). */
  eleveDossierFiling?: {
    filedAt: string;
    filedBy: string;
    eleveId: string;
    documentId: string;
    s3Key: string;
    title: string;
  } | null;
  oneDriveFilingPending?: boolean;
  oneDriveFilingError?: string;
  eleveDossierFilingPending?: boolean;
  eleveDossierFilingError?: string;
  /** Absences créées automatiquement (vs_absence_eleve) pour la période de stage. */
  stageAbsenceIds?: string[];
  /** PDF déposé / généré pour la convention. */
  uploadedPdf?: {
    s3Key: string;
    fileName: string;
    uploadedAt: string;
    /**
     * Origine du fichier principal :
     * - scolia_generated : PDF reconstruit depuis la préconvention
     * - paper_signed : scan papier (signature manuscrite conservée) ou import admin hors plateforme
     * - external_upload : dépôt élève / OCR
     */
    source?: "scolia_generated" | "paper_signed" | "external_upload";
  };
  /** Métadonnées extraction OCR / IA. */
  ocrMeta?: {
    extractedAt: string;
    matchedEleveIne?: string;
    matchScore?: number;
    raw?: Record<string, unknown>;
  };
};

export type StageOfferIndexEntry = {
  id: string;
  kind: StageOfferKind;
  status: StageOfferStatus;
  companyName: string;
  targetLevels: string[];
  schoolYear: string;
  createdAt: string;
};

export type StageConventionIndexEntry = {
  id: string;
  status: StageConventionStatus;
  studentName: string;
  className: string;
  level: string;
  companyName: string;
  internshipKind: StageInternshipKind;
  periodStart: string;
  periodEnd: string;
  schoolYear: string;
  updatedAt: string;
  stageLabel?: string;
  teacherReferentEmail?: string;
};

export type StageSignTokenRef = {
  conventionId: string;
  signatureId: string;
  role: StageSignerRole;
  createdAt: string;
};

export type StageStudentTokenRef = {
  conventionId: string;
  createdAt: string;
};

export function stageUid(prefix = "stg") {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 9)}`;
}

export function studentDossierKey(student: Pick<StageStudentInfo, "firstName" | "lastName" | "className">) {
  return `${student.lastName.trim().toLowerCase()}|${student.firstName.trim().toLowerCase()}|${student.className.trim().toLowerCase()}`;
}

export function currentStageSchoolYear(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = now.getMonth();
  if (m >= 8) return `${y}-${y + 1}`;
  return `${y - 1}-${y}`;
}

export const STAGE_OFFER_KIND_LABELS: Record<StageOfferKind, string> = {
  pfmp: "PFMP / Stage en entreprise",
  stage_observation: "Stage d'observation",
  job_ete: "Job d'été",
  autre: "Autre proposition",
};

export const STAGE_CONVENTION_STATUS_LABELS: Record<StageConventionStatus, string> = {
  draft: "Brouillon préconvention",
  preconvention_submitted: "Préconvention déposée",
  admin_review: "En validation administrative",
  admin_rejected: "Modification demandée",
  convention_deposited: "Convention déposée (PDF)",
  convention_ready: "Convention prête",
  signatures_pending: "Signatures en cours",
  signed: "Convention signée",
  cancelled: "Annulée",
  archived: "Archivée",
};

/** Confirmation obligatoire pour supprimer un stage (admin). */
export const STAGE_CANCEL_CONFIRM_WORD = "supprimer";

/** Motif prérempli pour refuser un stage déposé deux fois. */
export const STAGE_REFUSAL_DUPLICATE_REASON =
  "Doublon : ce stage a déjà été déposé (même entreprise, mêmes dates). La demande d'origine continue d'être traitée normalement.";

/** Longueur maximale d'un motif de refus. */
export const STAGE_REFUSAL_REASON_MAX = 1000;

/** Message affiché sur les liens publics après annulation. */
export const STAGE_CANCELLED_PUBLIC_MESSAGE =
  "Cette demande de stage a été annulée. Les liens de signature ne sont plus valides.";

export function isStageConventionCancelled(
  convention: { status: StageConventionStatus } | null | undefined,
): boolean {
  return convention?.status === "cancelled" || convention?.status === "archived";
}

export const STAGE_SIGNER_ROLE_LABELS: Record<StageSignerRole, string> = {
  eleve: "Élève",
  parent: "Responsable légal 1",
  parent_2: "Responsable légal 2",
  tuteur_entreprise: "Tuteur en entreprise",
  rh_entreprise: "RH entreprise",
  professeur_referent: "Professeur référent",
  professeur_principal: "Professeur principal",
  direction: "Direction de l'établissement scolaire",
  administratif: "Administratif",
};

const EXTERNAL_SIGNER_ROLES: StageSignerRole[] = [
  "parent",
  "parent_2",
  "tuteur_entreprise",
  "rh_entreprise",
];

export function isExternalStageSignerRole(role: StageSignerRole): boolean {
  return EXTERNAL_SIGNER_ROLES.includes(role);
}

export function isStageSignatureFullyValidated(sig: StageSignature): boolean {
  if (sig.status !== "signe") return false;
  // Une signature déposée vaut signature (plus de file « à valider »).
  if (sig.reviewStatus === "rejected") return false;
  return true;
}

/** Seuls les tuteurs / RH entreprise peuvent signer en imprimant papier. */
export function canStageSignerUsePaperUpload(role: StageSignerRole): boolean {
  return role === "tuteur_entreprise" || role === "rh_entreprise";
}

/**
 * Convention créée / importée par l'admin alors que le PDF était déjà entièrement
 * signé hors ScolIA (papier) — aucun circuit de signatures électroniques.
 */
export function isOfflinePaperConvention(convention: StageConvention): boolean {
  if (convention.status !== "signed") return false;
  if (convention.signatures.length > 0) return false;
  if (convention.uploadedPdf?.source === "paper_signed") return true;
  return convention.history.some((h) => h.action === "IMPORT_HORS_PLATEFORME");
}

export function isParentStageSignerRole(role: StageSignerRole): boolean {
  return role === "parent" || role === "parent_2";
}

/**
 * Convention complète quand tous les signataires requis ont validé.
 * Parents : les deux restent invitables et peuvent signer tant que d'autres
 * signataires sont en cours. Dès qu'un parent a signé et que tous les
 * non-parents ont validé, l'exigence « responsable légal » est satisfaite
 * (le second parent n'est plus bloquant — dernière signature skippable).
 */
export function conventionAllSignaturesValidated(signatures: StageSignature[]): boolean {
  if (signatures.length === 0) return false;

  const parentSigs = signatures.filter((s) => isParentStageSignerRole(s.role));
  const otherSigs = signatures.filter((s) => !isParentStageSignerRole(s.role));

  const parentsOk =
    parentSigs.length === 0 || parentSigs.some(isStageSignatureFullyValidated);

  return parentsOk && otherSigs.every(isStageSignatureFullyValidated);
}
