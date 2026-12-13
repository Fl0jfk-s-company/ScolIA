import type { PendingStageSignature } from "@/app/lib/stage-pending-signatures";

export type StageTab = "board" | "classe" | "repas" | "settings";

export type StagesHubPermissions = {
  canModerateOffers: boolean;
  canReviewPreconvention: boolean;
  /** File « dépôts à valider » — secrétariat (pas direction seule). */
  canSeeAdminDepositQueue: boolean;
  canViewAllConventions: boolean;
  canViewReferentConventions: boolean;
  canDepositOffer: boolean;
  canFileToOneDrive: boolean;
  canManageStageSettings: boolean;
  canManageReferents: boolean;
  canViewRepasAbsences?: boolean;
  referentOnly: boolean;
  /** Prof / staff en consultation seule (pas de validation ni relance). */
  consultOnly?: boolean;
  watcherOnly?: boolean;
  canViewClassRoster: boolean;
};

export type StagesHubBoardCard = {
  id: string;
  student?: { firstName: string; lastName: string };
  company?: { name: string };
  studentName?: string;
  companyName?: string;
  className?: string;
  /** ecole | college | lycee — pour filtre tableau de bord. */
  secteur?: "ecole" | "college" | "lycee" | null;
  status: string;
  /** Photo élève (URL signée), si disponible. */
  photoUrl?: string | null;
  /** Pastille courte : Stage | Convention | Horaires | E-mail tuteur. */
  depositKind?: string | null;
  tutorEmailChangePending?: boolean;
  scheduleChangePending?: boolean;
  /** Correction entreprise à valider (se traite dans la fiche, pas en validation rapide). */
  companyChangePending?: boolean;
  /** Dates du stage (ISO). */
  periodStart?: string | null;
  periodEnd?: string | null;
  /** Libellé FR des dates, ex. « du lundi 12 mai au vendredi 23 mai ». */
  periodLabel?: string | null;
  /** Résumé des horaires (jours + plages). */
  hoursSummary?: string | null;
  /** Alignement vs périodes officielles de la classe (file dépôts). */
  periodAlignment?: {
    status: "no_official_periods" | "aligned" | "outside";
    outside: boolean;
    shortMessage: string;
    referencePeriodLabel?: string | null;
  } | null;
  /** Avenant : dates demandées (si différentes). */
  requestedPeriodLabel?: string | null;
};

export type StagePaperReviewItem = {
  conventionId: string;
  signatureId: string;
  submissionId: string;
  studentName: string;
  className: string;
  companyName: string;
  roleLabel: string;
  signerName?: string;
  expectedEmail?: string;
  fromEmail?: string;
  channel: "web" | "email";
  receivedAt: string;
  versionCode: string;
};

export type StagesHubBoard = {
  /** Documents signés sur papier à vérifier (secrétariat / direction). */
  paperReviews?: StagePaperReviewItem[];
  viewer: string;
  viewerSecteurLabel?: string | null;
  permissions: StagesHubPermissions;
  counts: Record<string, number>;
  myPendingSignatures?: PendingStageSignature[];
  hasStoredSignature?: boolean;
  pendingOffers: Array<{ id: string; companyName: string; kind: string; targetLevels: string[] }>;
  adminQueue: StagesHubBoardCard[];
  signaturesPending: StagesHubBoardCard[];
  conventions: Array<{
    id: string;
    studentName: string;
    className: string;
    companyName: string;
    status: string;
    periodStart: string;
    periodEnd: string;
  }>;
};

export type StagesOfferForm = {
  kind: string;
  companyName: string;
  companyAddress: string;
  description: string;
  positionsCount: number;
  targetLevels: string[];
  periodStart: string;
  periodEnd: string;
  contactName: string;
  contactEmail: string;
  contactPhone: string;
  sector: string;
};
