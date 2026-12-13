import { randomBytes } from "crypto";
import { normalizeStageSchedule, validateStageSchedule, defaultStageSchedule, buildUniformWeekDays, STAGE_DEFAULT_WEEKDAYS } from "@/app/lib/stage-schedule";
import { resolveStagesDirectionEmail, stageCycleKindFromStudent, stageCycleLabel } from "@/app/lib/stage-config";
import {
  getStageConstraintsConfig,
  resolveCycleConstraints,
  validateStageScheduleConstraints,
  ageInYearsAt,
} from "@/app/lib/stage-constraints-config";
import { normalizeEleveDateNaissance } from "@/app/lib/eleves-config";
import { sanitizeElevePersonalEmail } from "@/app/lib/eleve-direction-email";
import { findEleveByIne } from "@/app/lib/eleves-registry";
import { generateAndStoreConventionPdf, isPaperBasedConventionPdf, isScoliaGeneratedConventionPdf, rewriteStoredPaperCopies } from "@/app/lib/stage-pdf-store";
import { paperSubmissionBlocker, submitPaperSignature } from "@/app/lib/stage-paper-submission";
import {
  stampSignatureOnConventionPdf,
  annotateSignatureStatusOnConventionPdf,
  adoptPaperSignedPdfAsConventionBase,
  backupConventionPdf,
  syncElectronicSignaturesOntoConventionPdf,
  roleStampsPdf,
} from "@/app/lib/stage-pdf-sign";
import {
  canRequestCompanyDetailsChange,
  describeCompanyDetailsChanges,
  parseCompanyDetails,
  pickCompanyDetails,
} from "@/app/lib/stage-company-details";
import { generateStageSecureCode, normalizeSignEmail } from "@/app/lib/stage-secure-code";
import {
  saveExternalSignaturePng,
  savePaperSignedPdf,
  parseExternalSignaturePng,
  parsePaperUploadBase64,
  normalizePaperUploadToPdf,
} from "@/app/lib/stage-external-signature-store";
import {
  STAGE_S3,
  STAGE_SIGNER_ROLE_LABELS,
  STAGE_CANCEL_CONFIRM_WORD,
  STAGE_CANCELLED_PUBLIC_MESSAGE,
  STAGE_REFUSAL_REASON_MAX,
  canStageSignerUsePaperUpload,
  conventionAllSignaturesValidated,
  currentStageSchoolYear,
  isExternalStageSignerRole,
  isStageConventionCancelled,
  isStageSignatureFullyValidated,
  stageCompanyRhDisplayName,
  STAGE_AMENDMENT_LINK_ROLES,
  STAGE_DISCUSSION_LINK_ROLES,
  stageCompanyWantsRhSigner,
  stageUid,
  type StageCompanyDetails,
  type StageConvention,
  type StageDiscussionMessage,
  type StageInternshipKind,
  type StageSchedule,
  type StageSignMethod,
  type StageSignature,
  type StageSignerRole,
  type StageSignTokenRef,
} from "@/app/lib/stage-types";
import {
  notifyAllStageSignatureRequests,
  notifyParentEmailVerification,
  notifyParentTutorEmailFailed,
  notifyStageAdminRefused,
  notifyStageAdminRejected,
  notifyStageAmendmentProposed,
  notifyStageCompanyChangeRequested,
  notifyStageDiscussionMessage,
  notifyStageFullySigned,
  notifyStagePreconventionSubmitted,
  notifyStageScheduleChangeRequested,
  notifyStageSignatureRejected,
  notifyStageSignatureRequest,
  notifyStageSignConfirmCode,
} from "@/app/lib/stage-notify";
import {
  getSignTokenRef,
  getSignCodeLookup,
  getStageConvention,
  getStudentTokenRef,
  deleteSignTokenRef,
  saveSignTokenRef,
  saveStageConvention,
  saveStudentTokenRef,
} from "@/app/lib/stage-storage";
import { ensureConventionReferent, resolvePrincipalSignerForClass } from "@/app/lib/stage-referents-config";
import { ensureClassRegisteredForStages } from "@/app/lib/stage-periods-config";
import { inferStudentLevelFromClass } from "@/app/lib/stage-student-identity";

export function generateStageToken() {
  return randomBytes(32).toString("base64url");
}

function isValidEmail(email: string): boolean {
  const v = email.trim().toLowerCase();
  return Boolean(v && /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(v));
}

function normalizeSiret(raw?: string): string {
  return String(raw ?? "").replace(/\D/g, "");
}

function resolveParent1Email(convention: StageConvention): string {
  return (
    convention.parentSignerEmail?.trim() ||
    convention.student.parent1Email?.trim() ||
    convention.student.parentEmail?.trim() ||
    ""
  );
}

function resolveParent2Email(convention: StageConvention): string {
  return (
    convention.parent2SignerEmail?.trim() ||
    convention.student.parent2Email?.trim() ||
    ""
  );
}

/** Un seul responsable suffit : e-mail 2 vide ou identique au 1 → on l'ignore.
 * Recalcule aussi le niveau depuis la classe (évite 2A → 3e fantôme qui masque le dossier lycée).
 */
function sanitizeConventionParents(convention: StageConvention): StageConvention {
  const parent1 = resolveParent1Email(convention);
  const parent2 = resolveParent2Email(convention);
  const className = convention.student.className?.trim() || "";
  const inferredLevel = className
    ? inferStudentLevelFromClass(className)
    : convention.student.level?.trim() || convention.student.level;

  const clearDuplicateParent2 =
    !parent2 || (Boolean(parent1) && parent2.toLowerCase() === parent1!.toLowerCase());

  return {
    ...convention,
    parent2SignerEmail: clearDuplicateParent2 ? undefined : parent2,
    student: {
      ...convention.student,
      className: className || convention.student.className,
      level: inferredLevel || convention.student.level,
      parent2Email: clearDuplicateParent2 ? undefined : parent2,
    },
  };
}

function optionalClearedString(raw: unknown, base?: string): string | undefined {
  if (typeof raw === "string") {
    const trimmed = raw.trim();
    return trimmed || undefined;
  }
  return base?.trim() || undefined;
}

function pushHistory(
  convention: StageConvention,
  by: string,
  action: string,
  note?: string,
): StageConvention {
  const now = new Date().toISOString();
  return {
    ...convention,
    updatedAt: now,
    history: [...convention.history, { at: now, by, action, note }],
  };
}

async function buildDefaultSignatures(convention: StageConvention): Promise<StageSignature[]> {
  const directionEmail = await resolveStagesDirectionEmail(
    convention.student.level,
    convention.student.className,
  );
  const principal = await resolvePrincipalSignerForClass(
    convention.student.className,
    convention.schoolYear,
  );

  const rhEmail = convention.company.rhEmail?.trim() || "";
  const wantsRh =
    stageCompanyWantsRhSigner(convention.company) && isValidEmail(rhEmail);
  const rhName = stageCompanyRhDisplayName(convention.company);

  const sigs: Array<{ role: StageSignerRole; email?: string; label?: string }> = [
    { role: "parent", email: resolveParent1Email(convention) },
    { role: "parent_2", email: resolveParent2Email(convention) },
    { role: "tuteur_entreprise", email: convention.company.tutorEmail },
    {
      role: "rh_entreprise",
      email: wantsRh ? rhEmail : undefined,
      label: rhName
        ? `${STAGE_SIGNER_ROLE_LABELS.rh_entreprise} — ${rhName}`
        : STAGE_SIGNER_ROLE_LABELS.rh_entreprise,
    },
    {
      role: "professeur_principal",
      email: principal?.email,
      label: principal?.name
        ? `${STAGE_SIGNER_ROLE_LABELS.professeur_principal} — ${principal.name}`
        : STAGE_SIGNER_ROLE_LABELS.professeur_principal,
    },
    { role: "direction", email: directionEmail },
  ];

  return sigs
    .filter((s) => s.email?.trim())
    .map((s) => ({
      id: stageUid("sig"),
      role: s.role,
      label: s.label || STAGE_SIGNER_ROLE_LABELS[s.role],
      status: "en_attente" as const,
      signEmail: s.email!.trim(),
    }));
}

/** Signatures après dépôt PDF : papier déjà signé (élève, parent, entreprise) + prof référent + direction en ligne. */
async function buildDepositedConventionSignatures(
  convention: StageConvention,
): Promise<StageSignature[]> {
  const directionEmail = await resolveStagesDirectionEmail(
    convention.student.level,
    convention.student.className,
  );
  const principal = await resolvePrincipalSignerForClass(
    convention.student.className,
    convention.schoolYear,
  );
  const now = new Date().toISOString();
  const paperSigned: StageSignature[] = [
    {
      id: stageUid("sig"),
      role: "eleve",
      label: STAGE_SIGNER_ROLE_LABELS.eleve,
      status: "signe",
      signedAt: now,
      signedBy: "Document papier",
    },
    {
      id: stageUid("sig"),
      role: "parent",
      label: STAGE_SIGNER_ROLE_LABELS.parent,
      status: "signe",
      signedAt: now,
      signedBy: "Document papier",
    },
    {
      id: stageUid("sig"),
      role: "tuteur_entreprise",
      label: STAGE_SIGNER_ROLE_LABELS.tuteur_entreprise,
      status: "signe",
      signedAt: now,
      signedBy: "Document papier",
    },
  ];

  const digitalRoles: Array<{ role: StageSignerRole; email?: string; label?: string }> = [
    {
      role: "professeur_principal",
      email: principal?.email,
      label: principal?.name
        ? `${STAGE_SIGNER_ROLE_LABELS.professeur_principal} — ${principal.name}`
        : STAGE_SIGNER_ROLE_LABELS.professeur_principal,
    },
    { role: "direction", email: directionEmail },
  ];
  const digitalPending = digitalRoles
    .filter((s) => s.email?.trim())
    .map((s) => ({
      id: stageUid("sig"),
      role: s.role,
      label: s.label || STAGE_SIGNER_ROLE_LABELS[s.role],
      status: "en_attente" as const,
      signEmail: s.email!.trim(),
    }));

  return [...paperSigned, ...digitalPending];
}

export async function ensureStudentAccessToken(convention: StageConvention): Promise<StageConvention> {
  if (convention.studentAccessToken) return convention;
  const token = generateStageToken();
  const ref = { conventionId: convention.id, createdAt: new Date().toISOString() };
  await saveStudentTokenRef(token, ref);
  return { ...convention, studentAccessToken: token };
}

async function attachSignTokens(convention: StageConvention): Promise<StageConvention> {
  const signatures: StageSignature[] = [];
  for (const sig of convention.signatures) {
    if (sig.status === "signe") {
      signatures.push(sig);
      continue;
    }
    const token = generateStageToken();
    const ref: StageSignTokenRef = {
      conventionId: convention.id,
      signatureId: sig.id,
      role: sig.role,
      createdAt: new Date().toISOString(),
    };
    await saveSignTokenRef(token, ref);
    signatures.push({
      ...sig,
      signToken: token,
      signSecureCode: undefined,
      signConfirmCode: undefined,
      signConfirmCodeSentAt: undefined,
      signSentAt: new Date().toISOString(),
    });
  }
  return { ...convention, signatures };
}

export async function resolveSignTokenBySecureCode(
  email: string,
  code: string,
): Promise<string | null> {
  const normalizedEmail = normalizeSignEmail(email);
  const normalizedCode = code.replace(/\D/g, "").trim();
  if (!normalizedEmail || normalizedCode.length !== 6) return null;
  const lookup = await getSignCodeLookup(normalizedEmail, normalizedCode);
  return lookup?.token ?? null;
}

async function resolveConventionDateNaissance(
  convention: StageConvention,
): Promise<string | undefined> {
  const fromStudent = normalizeEleveDateNaissance(convention.student.dateNaissance ?? "");
  if (fromStudent) return fromStudent;
  const ine = convention.ocrMeta?.matchedEleveIne?.trim();
  if (!ine) return undefined;
  try {
    const eleve = await findEleveByIne(ine);
    return normalizeEleveDateNaissance(eleve?.dateNaissance ?? "") || undefined;
  } catch {
    return undefined;
  }
}

async function validateConventionScheduleRules(
  convention: StageConvention,
  schedule: StageSchedule = convention.schedule,
): Promise<string | null> {
  const basic = validateStageSchedule(schedule);
  if (basic) return basic;

  const cycle = stageCycleKindFromStudent(
    convention.student.level,
    convention.student.className,
  );
  const config = await getStageConstraintsConfig(convention.schoolYear);
  const rules = resolveCycleConstraints(config, cycle);
  const dateNaissance = await resolveConventionDateNaissance(convention);
  return validateStageScheduleConstraints(schedule, {
    rules,
    blockedPeriods: config.blockedPeriods,
    dateNaissance,
    cycleLabel: stageCycleLabel(cycle),
  });
}

async function validateConventionForSubmit(convention: StageConvention): Promise<string | null> {
  const s = convention.student;
  if (!s.firstName.trim() || !s.lastName.trim() || !s.className.trim() || !s.level.trim()) {
    return "Identité élève incomplète.";
  }
  if (!convention.company.name.trim() || !convention.company.address.trim()) {
    return "Entreprise d'accueil incomplète (nom et adresse obligatoires).";
  }
  if (!convention.company.postalCode?.trim() || !convention.company.city?.trim()) {
    return "Indiquez le code postal et la ville de l'entreprise d'accueil.";
  }
  const postal = convention.company.postalCode.replace(/\s/g, "");
  if (!/^\d{5}$/.test(postal)) {
    return "Code postal invalide : 5 chiffres attendus.";
  }
  const siret = normalizeSiret(convention.company.siret);
  if (siret && siret.length !== 14) {
    return "SIRET invalide : 14 chiffres attendus (ou laissez le champ vide).";
  }
  if (!convention.company.tutorName.trim() || !convention.company.tutorEmail.trim()) {
    return "Tuteur en entreprise obligatoire (nom et e-mail).";
  }
  if (!isValidEmail(convention.company.tutorEmail)) {
    return "E-mail du tuteur en entreprise invalide.";
  }
  if (stageCompanyWantsRhSigner(convention.company)) {
    const rhFirst = convention.company.rhFirstName?.trim() || "";
    const rhLast = convention.company.rhLastName?.trim() || "";
    const rhEmail = convention.company.rhEmail?.trim() || "";
    if (!rhFirst || !rhLast) {
      return "RH supplémentaire : indiquez le prénom et le nom.";
    }
    if (!rhEmail) {
      return "RH supplémentaire : l'e-mail est obligatoire pour envoyer le lien de signature.";
    }
    if (!isValidEmail(rhEmail)) {
      return "RH supplémentaire : e-mail invalide (ex. prenom.nom@entreprise.fr).";
    }
  }
  const parent1 = resolveParent1Email(convention);
  const parent2 = resolveParent2Email(convention);
  if (!parent1 || !isValidEmail(parent1)) {
    return "Indiquez au moins un e-mail de responsable légal pour la signature.";
  }
  if (parent2 && !isValidEmail(parent2)) {
    return "E-mail du responsable légal 2 invalide.";
  }
  // Professeur référent : optionnel à la soumission (rattachement possible ensuite par l'établissement).
  return validateConventionScheduleRules(convention);
}

export async function submitPreconvention(
  convention: StageConvention,
  by: string,
): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  await ensureClassRegisteredForStages(convention.student.className, convention.schoolYear);
  let prepared = sanitizeConventionParents(await ensureConventionReferent(convention));
  const err = await validateConventionForSubmit(prepared);
  if (err) return { ok: false, error: err };

  let next = pushHistory(
    { ...prepared, status: "admin_review" },
    by,
    "PRECONVENTION_SOUMISE",
  );
  await saveStageConvention(next);
  void notifyStagePreconventionSubmitted(next).catch((e) =>
    console.error("[stages] notify preconvention:", e),
  );
  return { ok: true, convention: next };
}

const PARENT_VERIFY_TTL_MS = 30 * 60 * 1000;
const SIGN_CONFIRM_TTL_MS = 30 * 60 * 1000;

export async function sendParentEmailVerificationCode(
  convention: StageConvention,
): Promise<
  | { ok: true; convention: StageConvention; sent: boolean; reason?: string }
  | { ok: false; error: string }
> {
  const cleaned = sanitizeConventionParents(convention);
  const email =
    cleaned.parentSignerEmail?.trim() ||
    cleaned.student.parent1Email?.trim() ||
    cleaned.student.parentEmail?.trim() ||
    "";
  if (!email || !isValidEmail(email)) {
    return { ok: false, error: "Adresse e-mail du responsable légal invalide." };
  }

  const code = generateStageSecureCode();
  const now = new Date().toISOString();
  const next: StageConvention = {
    ...cleaned,
    parentEmailVerification: {
      email: email.toLowerCase(),
      code,
      sentAt: now,
      verifiedAt: undefined,
    },
    updatedAt: now,
  };
  await saveStageConvention(next);

  const mail = await notifyParentEmailVerification({
    to: email,
    studentName: `${cleaned.student.firstName} ${cleaned.student.lastName}`.trim(),
    code,
  });

  return {
    ok: true,
    convention: next,
    sent: mail.sentCount > 0,
    reason: mail.sentCount === 0 ? mail.reason : undefined,
  };
}

export async function confirmParentEmailVerificationCode(
  convention: StageConvention,
  code: string,
): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const pending = convention.parentEmailVerification;
  if (!pending?.code || !pending.sentAt) {
    return { ok: false, error: "Aucun code n'a été envoyé. Demandez d'abord un code." };
  }
  const age = Date.now() - new Date(pending.sentAt).getTime();
  if (age > PARENT_VERIFY_TTL_MS) {
    return { ok: false, error: "Code expiré. Demandez un nouveau code." };
  }
  const expected = pending.code.replace(/\D/g, "");
  const given = code.replace(/\D/g, "").trim();
  if (expected !== given) {
    return { ok: false, error: "Code incorrect." };
  }

  const email =
    convention.parentSignerEmail?.trim() ||
    convention.student.parent1Email?.trim() ||
    convention.student.parentEmail?.trim() ||
    pending.email;
  if (email.toLowerCase() !== pending.email.toLowerCase()) {
    return {
      ok: false,
      error: "L'e-mail a changé depuis l'envoi du code. Demandez un nouveau code.",
    };
  }

  const now = new Date().toISOString();
  const next: StageConvention = {
    ...convention,
    parentEmailVerification: {
      ...pending,
      verifiedAt: now,
    },
    updatedAt: now,
  };
  await saveStageConvention(next);
  return { ok: true, convention: next };
}

/** Met à jour l'e-mail tuteur et relance la signature si déjà en cours. */
export async function updateTutorEmailAndResend(params: {
  convention: StageConvention;
  tutorEmail: string;
  tutorName?: string;
  historyBy?: string;
  historyAction?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const email = params.tutorEmail.trim().toLowerCase();
  if (!isValidEmail(email)) {
    return { ok: false, error: "Adresse e-mail du tuteur invalide." };
  }

  const now = new Date().toISOString();
  let next: StageConvention = {
    ...params.convention,
    company: {
      ...params.convention.company,
      tutorEmail: email,
      tutorName: params.tutorName?.trim() || params.convention.company.tutorName,
    },
    tutorEmailChangeRequest: undefined,
    updatedAt: now,
  };
  next = pushHistory(
    next,
    params.historyBy || "Administratif",
    params.historyAction || "TUTEUR_EMAIL_MODIFIE",
    email,
  );

  if (next.status === "signatures_pending") {
    const tutorSig = next.signatures.find(
      (s) => s.role === "tuteur_entreprise" && s.status === "en_attente",
    );
    if (tutorSig) {
      const token = generateStageToken();
      const ref: StageSignTokenRef = {
        conventionId: next.id,
        signatureId: tutorSig.id,
        role: tutorSig.role,
        createdAt: now,
      };
      await saveSignTokenRef(token, ref);
      next = {
        ...next,
        signatures: next.signatures.map((s) =>
          s.id === tutorSig.id
            ? {
                ...s,
                signEmail: email,
                signToken: token,
                paperSubmission: undefined,
                signSecureCode: undefined,
                signConfirmCode: undefined,
                signConfirmCodeSentAt: undefined,
                signSentAt: now,
              }
            : s,
        ),
      };
      await saveStageConvention(next);
      const updatedSig = next.signatures.find((s) => s.id === tutorSig.id)!;
      const mail = await notifyStageSignatureRequest(next, updatedSig);
      if (!mail.sent) {
        void notifyParentTutorEmailFailed(next, email, mail.error).catch(() => undefined);
        return {
          ok: false,
          error:
            "L'e-mail du tuteur a été enregistré, mais l'envoi a encore échoué. Vérifiez l'adresse.",
        };
      }
      return { ok: true, convention: next };
    }
  }

  await saveStageConvention(next);
  return { ok: true, convention: next };
}

const COMPANY_CHANGE_PENDING_ERROR =
  "Une correction des informations de l'entreprise attend la validation de l'établissement. La signature est suspendue jusqu'à décision.";

const COMPANY_CONTACTS_EDITABLE_STATUSES = [
  "signatures_pending",
  "signed",
] as const;

export type StageCompanyContactsUpdate = {
  tutorName: string;
  tutorEmail: string;
  tutorPhone?: string;
  rhExtraSigner: boolean;
  rhFirstName?: string;
  rhLastName?: string;
  rhEmail?: string;
};

function normalizeOptionalPhone(value: string | undefined): string | undefined {
  const trimmed = value?.trim() || "";
  return trimmed || undefined;
}

function companyContactIdentityKey(name: string, email: string): string {
  return `${name.trim().toLowerCase()}|${email.trim().toLowerCase()}`;
}

async function clearSignatureDepositFields(sig: StageSignature): Promise<StageSignature> {
  if (sig.signToken) {
    try {
      await deleteSignTokenRef(sig.signToken);
    } catch {
      /* ignore */
    }
  }
  return {
    ...sig,
    status: "en_attente",
    signedAt: undefined,
    signedBy: undefined,
    signMethod: undefined,
    signaturePngS3Key: undefined,
    paperUploadS3Key: undefined,
    paperUploadFileName: undefined,
    paperSubmission: undefined,
    paperAppended: undefined,
    reviewStatus: undefined,
    reviewNote: undefined,
    reviewedAt: undefined,
    reviewedBy: undefined,
    signConfirmCode: undefined,
    signConfirmCodeSentAt: undefined,
    signToken: undefined,
    signSecureCode: undefined,
    signSentAt: undefined,
  };
}

/**
 * Admin / direction : renseigner le SIRET de l'entreprise après coup (famille qui ne
 * l'avait pas saisi). Ajout possible à toute étape ; modification d'un SIRET existant
 * seulement tant que personne n'a signé (le document signé ne doit pas changer en douce).
 */
export async function updateConventionCompanySiret(params: {
  conventionId: string;
  siret: string;
  byName: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  if (isStageConventionCancelled(convention)) {
    return { ok: false, error: "Ce stage a été supprimé." };
  }

  const siret = normalizeSiret(params.siret);
  if (siret.length !== 14) {
    return { ok: false, error: "SIRET invalide : 14 chiffres attendus." };
  }
  const previous = normalizeSiret(convention.company.siret);
  if (previous === siret) return { ok: false, error: "Aucune modification détectée." };
  if (previous && convention.signatures.some((s) => s.status === "signe")) {
    return {
      ok: false,
      error:
        "Le SIRET figure déjà sur un document signé : il ne peut plus être modifié ici. Faites un avenant si besoin.",
    };
  }

  let next: StageConvention = {
    ...convention,
    company: { ...convention.company, siret },
    updatedAt: new Date().toISOString(),
  };
  next = pushHistory(
    next,
    params.byName,
    previous ? "SIRET_MODIFIE" : "SIRET_AJOUTE",
    previous ? `${previous} → ${siret}` : siret,
  );
  // Document généré par ScolIA : on le régénère pour que le SIRET y figure.
  // Document papier / déposé : il reste tel quel, le SIRET est conservé dans le dossier.
  if (isScoliaGeneratedConventionPdf(next)) {
    next = await generateAndStoreConventionPdf(next);
  }
  await saveStageConvention(next);
  return { ok: true, convention: next };
}

type CompanyDetailsResult =
  | { ok: true; convention: StageConvention; message: string }
  | { ok: false; error: string };

/**
 * La convention peut-elle être refaite avec de nouvelles informations entreprise ?
 * Renvoie le motif de blocage, ou null.
 */
function companyDetailsEditBlocker(convention: StageConvention): string | null {
  if (isStageConventionCancelled(convention)) return "Ce stage a été supprimé.";
  if (convention.status === "admin_review") return null;
  if (convention.status !== "signatures_pending" && convention.status !== "signed") {
    return "Modification possible uniquement en validation, pendant les signatures ou après signature.";
  }
  // Après validation, on ne sait refaire que le document généré par ScolIA.
  if (!convention.history.some((h) => h.action === "ADMIN_VALIDE")) {
    return "Cette convention est un document déposé : ScolIA ne peut pas le réécrire. Il faut déposer une nouvelle version.";
  }
  return null;
}

/**
 * Applique la correction : si les signatures étaient lancées, elles repartent toutes
 * à zéro, le PDF est refait (l'ancien est copié à côté) et chacun est relancé.
 */
async function applyCompanyDetails(
  convention: StageConvention,
  details: StageCompanyDetails,
  byName: string,
  note?: string,
): Promise<CompanyDetailsResult> {
  const previous = pickCompanyDetails(convention.company);
  let next: StageConvention = {
    ...convention,
    company: { ...convention.company, ...details },
    companyChangeRequest: undefined,
    updatedAt: new Date().toISOString(),
  };
  next = pushHistory(
    next,
    byName,
    "ENTREPRISE_MODIFIEE",
    [describeCompanyDetailsChanges(previous, details), note?.trim()].filter(Boolean).join(" · "),
  );

  const needsResign =
    convention.status === "signatures_pending" || convention.status === "signed";
  if (!needsResign) {
    if (isScoliaGeneratedConventionPdf(next)) next = await generateAndStoreConventionPdf(next);
    await saveStageConvention(next);
    return { ok: true, convention: next, message: "Informations de l'entreprise mises à jour." };
  }

  const hadSignature = convention.signatures.some((s) => s.status === "signe");
  if (hadSignature) {
    const backupKey = await backupConventionPdf(convention, "avant-modification");
    if (backupKey) {
      next = pushHistory(next, "Système", "PDF_ARCHIVE_AVANT_MODIFICATION", backupKey);
    }
  }
  next = await resetAllSignaturesForResign(next);
  next = pushHistory(
    next,
    "Système",
    "SIGNATURES_REINITIALISEES",
    "Informations entreprise modifiées — tous les signataires doivent re-signer.",
  );
  // Un scan papier adopté contient les anciennes informations : on repart du PDF ScolIA.
  next = await generateAndStoreConventionPdf(next);
  await saveStageConvention(next);

  const mails = await notifyAllStageSignatureRequests(next, {
    notice:
      "Les informations de l'entreprise ont été corrigées sur la convention. Les signatures précédentes sont annulées et les anciens liens ne fonctionnent plus : merci de signer cette nouvelle version.",
  });
  const failed = mails.total - mails.sentCount;
  return {
    ok: true,
    convention: next,
    message: [
      "Informations mises à jour. Toutes les signatures repartent à zéro.",
      `${mails.sentCount} demande(s) de signature envoyée(s).`,
      failed > 0 ? `Attention : ${failed} envoi(s) en échec.` : "",
    ]
      .filter(Boolean)
      .join(" "),
  };
}

/** Admin / direction : correction immédiate des informations de l'entreprise. */
export async function updateConventionCompanyDetails(params: {
  convention: StageConvention;
  details: unknown;
  byName: string;
}): Promise<CompanyDetailsResult> {
  const { convention } = params;
  const blocker = companyDetailsEditBlocker(convention);
  if (blocker) return { ok: false, error: blocker };
  if (convention.companyChangeRequest) {
    return {
      ok: false,
      error: "Une correction demandée par l'entreprise attend votre décision : traitez-la d'abord.",
    };
  }
  if (convention.scheduleChangeRequest) {
    return { ok: false, error: "Une demande d'avenant est en attente : traitez-la d'abord." };
  }
  const parsed = parseCompanyDetails(params.details, convention.company);
  if (!parsed.ok) return parsed;
  return applyCompanyDetails(convention, parsed.details, params.byName);
}

/** Tuteur / RH : demande de correction via le lien de signature (sans application immédiate). */
export async function requestCompanyDetailsChange(params: {
  token: string;
  details: unknown;
  note?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const ref = await getSignTokenRef(params.token);
  if (!ref) return { ok: false, error: "Lien invalide." };
  const convention = await getStageConvention(ref.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  const signature = convention.signatures.find((s) => s.id === ref.signatureId);
  if (!signature || signature.signToken !== params.token) {
    return { ok: false, error: "Signature introuvable." };
  }
  if (!canRequestCompanyDetailsChange(convention, signature.role)) {
    return {
      ok: false,
      error: "Seuls le tuteur et le RH peuvent corriger l'entreprise, pendant ou après les signatures.",
    };
  }
  const blocker = companyDetailsEditBlocker(convention);
  if (blocker) return { ok: false, error: blocker };
  if (convention.companyChangeRequest || convention.scheduleChangeRequest) {
    return { ok: false, error: "Une demande est déjà en attente de validation par l'établissement." };
  }
  const parsed = parseCompanyDetails(params.details, convention.company);
  if (!parsed.ok) return parsed;

  const now = new Date().toISOString();
  const byLabel = signature.label || STAGE_SIGNER_ROLE_LABELS[signature.role];
  const previous = pickCompanyDetails(convention.company);
  let next: StageConvention = {
    ...convention,
    companyChangeRequest: {
      requested: parsed.details,
      previous,
      requestedAt: now,
      requestedByRole: signature.role,
      requestedByLabel: byLabel,
      note: params.note?.trim().slice(0, 1000) || undefined,
    },
    updatedAt: now,
  };
  next = pushHistory(
    next,
    byLabel,
    "ENTREPRISE_MODIF_DEMANDEE",
    describeCompanyDetailsChanges(previous, parsed.details),
  );
  await saveStageConvention(next);
  void notifyStageCompanyChangeRequested(next).catch((e) =>
    console.error("[stages] notify company change request:", e),
  );
  return { ok: true, convention: next };
}

/** Validation / refus administratif d'une correction demandée par l'entreprise. */
export async function reviewCompanyDetailsChange(params: {
  convention: StageConvention;
  approved: boolean;
  byName: string;
  note?: string;
}): Promise<CompanyDetailsResult> {
  const { convention } = params;
  const req = convention.companyChangeRequest;
  if (!req?.requested) return { ok: false, error: "Aucune correction en attente." };

  if (!params.approved) {
    let next: StageConvention = {
      ...convention,
      companyChangeRequest: undefined,
      updatedAt: new Date().toISOString(),
    };
    next = pushHistory(next, params.byName, "ENTREPRISE_MODIF_REFUSEE", params.note?.trim());
    await saveStageConvention(next);
    const requester = next.signatures.find(
      (s) => s.role === req.requestedByRole && s.status === "en_attente",
    );
    if (requester) {
      void notifyStageSignatureRequest(next, requester, {
        notice:
          "Votre demande de correction des informations de l'entreprise n'a pas été retenue par l'établissement. La convention reste inchangée.",
      }).catch((e) => console.error("[stages] notify company change refused:", e));
    }
    return { ok: true, convention: next, message: "Correction refusée : la convention est inchangée." };
  }

  const blocker = companyDetailsEditBlocker(convention);
  if (blocker) return { ok: false, error: blocker };
  return applyCompanyDetails(convention, req.requested, params.byName, params.note);
}

/**
 * Admin / direction : modifier tuteur et/ou RH même après validation administrative,
 * pendant les signatures ou après signature complète.
 * Si l'identité (nom / e-mail) change alors que la signature était déposée, elle est
 * annulée et une nouvelle demande peut être renvoyée au contact mis à jour.
 */
export async function updateCompanyContactsAfterValidation(params: {
  convention: StageConvention;
  contacts: StageCompanyContactsUpdate;
  byName: string;
}): Promise<
  | {
      ok: true;
      convention: StageConvention;
      message: string;
      resentRoles: StageSignerRole[];
    }
  | { ok: false; error: string }
> {
  const { convention } = params;
  if (
    !COMPANY_CONTACTS_EDITABLE_STATUSES.includes(
      convention.status as (typeof COMPANY_CONTACTS_EDITABLE_STATUSES)[number],
    )
  ) {
    return {
      ok: false,
      error:
        "Modification possible uniquement lorsque les signatures sont en cours ou déjà déposées.",
    };
  }

  const tutorName = params.contacts.tutorName.trim();
  const tutorEmail = params.contacts.tutorEmail.trim().toLowerCase();
  const tutorPhone = normalizeOptionalPhone(params.contacts.tutorPhone);
  if (!tutorName) {
    return { ok: false, error: "Nom du tuteur obligatoire." };
  }
  if (!isValidEmail(tutorEmail)) {
    return { ok: false, error: "Adresse e-mail du tuteur invalide." };
  }

  const wantsRh = params.contacts.rhExtraSigner === true;
  const rhFirstName = wantsRh ? params.contacts.rhFirstName?.trim() || "" : "";
  const rhLastName = wantsRh ? params.contacts.rhLastName?.trim() || "" : "";
  const rhEmail = wantsRh ? params.contacts.rhEmail?.trim().toLowerCase() || "" : "";
  if (wantsRh) {
    if (!rhFirstName || !rhLastName) {
      return { ok: false, error: "Prénom et nom du RH obligatoires." };
    }
    if (!isValidEmail(rhEmail)) {
      return { ok: false, error: "Adresse e-mail du RH invalide." };
    }
  }

  const prev = convention.company;
  const prevTutorKey = companyContactIdentityKey(prev.tutorName || "", prev.tutorEmail || "");
  const nextTutorKey = companyContactIdentityKey(tutorName, tutorEmail);
  const tutorIdentityChanged = prevTutorKey !== nextTutorKey;
  const tutorPhoneChanged = (prev.tutorPhone || "") !== (tutorPhone || "");

  const prevWantsRh = stageCompanyWantsRhSigner(prev);
  const prevRhName = stageCompanyRhDisplayName(prev);
  const prevRhKey = companyContactIdentityKey(prevRhName, prev.rhEmail || "");
  const nextRhName = stageCompanyRhDisplayName({ rhFirstName, rhLastName });
  const nextRhKey = companyContactIdentityKey(nextRhName, rhEmail);
  const rhIdentityChanged = prevWantsRh !== wantsRh || (wantsRh && prevRhKey !== nextRhKey);

  if (!tutorIdentityChanged && !tutorPhoneChanged && !rhIdentityChanged) {
    return { ok: false, error: "Aucune modification détectée." };
  }

  const now = new Date().toISOString();
  const nextCompany = {
    ...prev,
    tutorName,
    tutorEmail,
    tutorPhone,
    rhExtraSigner: wantsRh,
    rhFirstName: wantsRh ? rhFirstName : undefined,
    rhLastName: wantsRh ? rhLastName : undefined,
    rhEmail: wantsRh ? rhEmail : undefined,
  };

  let signatures = [...convention.signatures];
  const resentRoles: StageSignerRole[] = [];
  const revokedSigned: StageSignature[] = [];
  let touchedSignatureCircuit = false;

  const syncRoleSigner = async (opts: {
    role: "tuteur_entreprise" | "rh_entreprise";
    email: string;
    label: string;
    identityChanged: boolean;
    ensurePresent: boolean;
  }) => {
    const existing = signatures.find((s) => s.role === opts.role);
    if (!opts.ensurePresent) {
      if (!existing) return;
      if (existing.status === "signe") {
        revokedSigned.push(existing);
      }
      if (existing.signToken) {
        try {
          await deleteSignTokenRef(existing.signToken);
        } catch {
          /* ignore */
        }
      }
      signatures = signatures.filter((s) => s.id !== existing.id);
      touchedSignatureCircuit = true;
      return;
    }

    if (!existing) {
      const created = await issuePendingSignatory(
        convention.id,
        opts.role,
        opts.email,
        opts.label,
      );
      signatures = [...signatures, created];
      resentRoles.push(opts.role);
      touchedSignatureCircuit = true;
      return;
    }

    const emailChanged =
      (existing.signEmail || "").trim().toLowerCase() !== opts.email.trim().toLowerCase();
    const wasSigned = existing.status === "signe";
    const needsReset = opts.identityChanged || emailChanged;

    if (!needsReset) {
      if (existing.label !== opts.label) {
        signatures = signatures.map((s) =>
          s.id === existing.id ? { ...s, label: opts.label, signEmail: opts.email } : s,
        );
      }
      return;
    }

    let resetSig = await clearSignatureDepositFields(existing);
    if (wasSigned) {
      revokedSigned.push(existing);
    }
    resetSig = {
      ...resetSig,
      label: opts.label,
      signEmail: opts.email,
    };
    resetSig = await regenerateSignatureToken(convention.id, resetSig);
    signatures = signatures.map((s) => (s.id === existing.id ? resetSig : s));
    resentRoles.push(opts.role);
    touchedSignatureCircuit = true;
  };

  await syncRoleSigner({
    role: "tuteur_entreprise",
    email: tutorEmail,
    label: STAGE_SIGNER_ROLE_LABELS.tuteur_entreprise,
    identityChanged: tutorIdentityChanged,
    ensurePresent: true,
  });

  await syncRoleSigner({
    role: "rh_entreprise",
    email: rhEmail,
    label: nextRhName
      ? `${STAGE_SIGNER_ROLE_LABELS.rh_entreprise} — ${nextRhName}`
      : STAGE_SIGNER_ROLE_LABELS.rh_entreprise,
    identityChanged: rhIdentityChanged,
    ensurePresent: wantsRh,
  });

  const allValidated = conventionAllSignaturesValidated(signatures);
  let nextStatus = convention.status;
  if (touchedSignatureCircuit) {
    nextStatus = allValidated ? "signed" : "signatures_pending";
  }

  let next: StageConvention = {
    ...convention,
    company: nextCompany,
    signatures,
    status: nextStatus,
    tutorEmailChangeRequest: undefined,
    updatedAt: now,
  };

  const historyBits: string[] = [];
  if (tutorIdentityChanged || tutorPhoneChanged) {
    historyBits.push(
      `tuteur: ${prev.tutorName || "?"} <${prev.tutorEmail || "?"}> → ${tutorName} <${tutorEmail}>`,
    );
  }
  if (rhIdentityChanged) {
    historyBits.push(
      wantsRh
        ? `RH: ${prevRhName || "—"} <${prev.rhEmail || "—"}> → ${nextRhName} <${rhEmail}>`
        : `RH retiré (${prevRhName || prev.rhEmail || "—"})`,
    );
  }
  next = pushHistory(
    next,
    params.byName,
    "CONTACTS_ENTREPRISE_MODIFIES",
    historyBits.join(" · ") || "Contacts entreprise mis à jour",
  );
  if (revokedSigned.length > 0) {
    next = pushHistory(
      next,
      "Système",
      "SIGNATURES_INVALIDEES_CONTACTS",
      revokedSigned.map((s) => s.role).join(", "),
    );
  }

  for (const revoked of revokedSigned) {
    next = await rebuildConventionPdfAfterSignatureRevoke(next, revoked);
  }
  if (
    revokedSigned.length === 0 &&
    (tutorIdentityChanged || rhIdentityChanged) &&
    isScoliaGeneratedConventionPdf(next)
  ) {
    next = await generateAndStoreConventionPdf(next);
  }

  await saveStageConvention(next);

  const uniqueResend = [...new Set(resentRoles)];
  const mailFailures: string[] = [];
  for (const role of uniqueResend) {
    const sig = next.signatures.find((s) => s.role === role && s.status === "en_attente");
    if (!sig) continue;
    const mail = await notifyStageSignatureRequest(next, sig);
    if (!mail.sent) {
      mailFailures.push(role === "tuteur_entreprise" ? "tuteur" : "RH");
      if (role === "tuteur_entreprise") {
        void notifyParentTutorEmailFailed(next, tutorEmail, mail.error).catch(() => undefined);
      }
    }
  }

  const parts: string[] = ["Contacts entreprise mis à jour."];
  if (uniqueResend.length > 0) {
    parts.push(
      uniqueResend.includes("tuteur_entreprise") && uniqueResend.includes("rh_entreprise")
        ? "Demande de signature renvoyée au tuteur et au RH."
        : uniqueResend.includes("tuteur_entreprise")
          ? "Demande de signature renvoyée au tuteur."
          : "Demande de signature renvoyée au RH.",
    );
  }
  if (mailFailures.length > 0) {
    return {
      ok: false,
      error: `Contacts enregistrés, mais l'envoi a échoué pour : ${mailFailures.join(", ")}. Vérifiez les adresses.`,
    };
  }

  return {
    ok: true,
    convention: next,
    message: parts.join(" "),
    resentRoles: uniqueResend,
  };
}

/** Le tuteur entreprise n'a pas encore signé → l'élève peut demander un changement d'e-mail. */
export function canRequestTutorEmailChange(convention: StageConvention): boolean {
  if (convention.status !== "signatures_pending") return false;
  const tutorSig = convention.signatures.find((s) => s.role === "tuteur_entreprise");
  if (!tutorSig) return false;
  return !isStageSignatureFullyValidated(tutorSig) && tutorSig.status !== "refuse";
}

/** Demande élève : nouvel e-mail tuteur (sans application immédiate). */
export async function requestTutorEmailChange(params: {
  convention: StageConvention;
  tutorEmail: string;
  note?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  if (!canRequestTutorEmailChange(params.convention)) {
    return {
      ok: false,
      error:
        "Impossible de demander un changement : le tuteur a déjà signé, ou les signatures ne sont pas en cours.",
    };
  }
  const email = params.tutorEmail.trim().toLowerCase();
  if (!isValidEmail(email)) {
    return { ok: false, error: "Adresse e-mail du tuteur invalide." };
  }
  const current = params.convention.company.tutorEmail.trim().toLowerCase();
  if (email === current) {
    return { ok: false, error: "Cette adresse est déjà celle du tuteur." };
  }

  const now = new Date().toISOString();
  let next: StageConvention = {
    ...params.convention,
    tutorEmailChangeRequest: {
      requestedEmail: email,
      previousEmail: params.convention.company.tutorEmail.trim(),
      requestedAt: now,
      note: params.note?.trim() || undefined,
    },
    updatedAt: now,
  };
  next = pushHistory(next, "Élève", "TUTEUR_EMAIL_DEMANDE", `${current} → ${email}`);
  await saveStageConvention(next);
  return { ok: true, convention: next };
}

/** Validation / refus administratif d'une demande de changement d'e-mail tuteur. */
export async function reviewTutorEmailChangeRequest(params: {
  convention: StageConvention;
  approved: boolean;
  byName: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const req = params.convention.tutorEmailChangeRequest;
  if (!req?.requestedEmail) {
    return { ok: false, error: "Aucune demande de changement d'e-mail tuteur en attente." };
  }

  if (!params.approved) {
    const now = new Date().toISOString();
    let next: StageConvention = {
      ...params.convention,
      tutorEmailChangeRequest: undefined,
      updatedAt: now,
    };
    next = pushHistory(
      next,
      params.byName,
      "TUTEUR_EMAIL_DEMANDE_REFUSEE",
      req.requestedEmail,
    );
    await saveStageConvention(next);
    return { ok: true, convention: next };
  }

  if (!canRequestTutorEmailChange(params.convention)) {
    return {
      ok: false,
      error: "Le tuteur a déjà signé : la demande ne peut plus être appliquée.",
    };
  }

  return updateTutorEmailAndResend({
    convention: params.convention,
    tutorEmail: req.requestedEmail,
    historyBy: params.byName,
    historyAction: "TUTEUR_EMAIL_DEMANDE_VALIDEE",
  });
}

function scheduleFingerprint(schedule: StageSchedule): string {
  return JSON.stringify(normalizeStageSchedule(schedule));
}

/** Parties autorisées à demander un avenant via le lien pendant les signatures. */
export function canRequestScheduleChange(convention: StageConvention, role: StageSignerRole): boolean {
  if (convention.status !== "signatures_pending" && convention.status !== "signed") return false;
  if (!STAGE_AMENDMENT_LINK_ROLES.includes(role)) return false;
  const sig = convention.signatures.find((s) => s.role === role);
  if (!sig || sig.status === "refuse") return false;
  return true;
}

export function canAccessStageDiscussionViaLink(role: StageSignerRole): boolean {
  return STAGE_DISCUSSION_LINK_ROLES.includes(role);
}

/** Demande d'avenant via lien signature (sans application immédiate). */
export async function requestScheduleChange(params: {
  token: string;
  schedule: unknown;
  note?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const ref = await getSignTokenRef(params.token);
  if (!ref) return { ok: false, error: "Lien invalide." };

  const convention = await getStageConvention(ref.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };

  const signature = convention.signatures.find((s) => s.id === ref.signatureId);
  if (!signature || signature.signToken !== params.token) {
    return { ok: false, error: "Signature introuvable." };
  }
  if (!canRequestScheduleChange(convention, signature.role)) {
    return {
      ok: false,
      error:
        "Vous ne pouvez pas demander un avenant pour cette convention (rôle ou statut non autorisé).",
    };
  }
  if (convention.companyChangeRequest) {
    return { ok: false, error: COMPANY_CHANGE_PENDING_ERROR };
  }
  if (convention.scheduleChangeRequest) {
    return {
      ok: false,
      error: "Une demande d'avenant est déjà en attente de validation administrative.",
    };
  }

  const requestedSchedule = normalizeStageSchedule(params.schedule);
  const scheduleError = await validateConventionScheduleRules(convention, requestedSchedule);
  if (scheduleError) return { ok: false, error: scheduleError };

  if (scheduleFingerprint(requestedSchedule) === scheduleFingerprint(convention.schedule)) {
    return {
      ok: false,
      error: "Aucune modification détectée par rapport à la période et aux horaires actuels.",
    };
  }

  const now = new Date().toISOString();
  const byLabel = signature.label || STAGE_SIGNER_ROLE_LABELS[signature.role];
  let next: StageConvention = {
    ...convention,
    scheduleChangeRequest: {
      requestedSchedule,
      previousSchedule: normalizeStageSchedule(convention.schedule),
      requestedAt: now,
      requestedByRole: signature.role,
      requestedByLabel: byLabel,
      note: params.note?.trim() || undefined,
      source: "sign_link",
    },
    updatedAt: now,
  };
  next = pushHistory(
    next,
    byLabel,
    "AVENANT_DEMANDE",
    `${convention.schedule.periodStart}→${convention.schedule.periodEnd} → ${requestedSchedule.periodStart}→${requestedSchedule.periodEnd}`,
  );
  await saveStageConvention(next);
  void notifyStageScheduleChangeRequested(next).catch((e) =>
    console.error("[stages] notify schedule change request:", e),
  );
  void notifyStageAmendmentProposed(next).catch((e) =>
    console.error("[stages] notify amendment parties:", e),
  );
  return { ok: true, convention: next };
}

/**
 * Demande d'avenant initiée par l'établissement (secrétariat / direction).
 * Suspend les signatures jusqu'à application ; notifie les parties via leurs liens.
 */
export async function proposeStaffScheduleAmendment(params: {
  convention: StageConvention;
  schedule: unknown;
  note?: string;
  byName: string;
  stagePeriodId?: string;
  stageLabel?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const convention = params.convention;
  if (
    convention.status !== "admin_review" &&
    convention.status !== "signatures_pending" &&
    convention.status !== "signed" &&
    convention.status !== "convention_deposited"
  ) {
    return {
      ok: false,
      error: "Un avenant n'est possible qu'en validation, signatures en cours, ou convention signée.",
    };
  }
  if (convention.scheduleChangeRequest) {
    return {
      ok: false,
      error: "Une demande d'avenant est déjà en attente.",
    };
  }

  const requestedSchedule = normalizeStageSchedule(params.schedule);
  const scheduleError = await validateConventionScheduleRules(convention, requestedSchedule);
  if (scheduleError) return { ok: false, error: scheduleError };

  if (scheduleFingerprint(requestedSchedule) === scheduleFingerprint(convention.schedule)) {
    return {
      ok: false,
      error: "Aucune modification détectée par rapport à la période et aux horaires actuels.",
    };
  }

  const now = new Date().toISOString();
  const note =
    params.note?.trim() ||
    "Avenant demandé par l'établissement : une partie des dates initiales n'est pas compatible avec le calendrier scolaire (élèves en cours).";

  let next: StageConvention = {
    ...convention,
    stagePeriodId: params.stagePeriodId?.trim() || convention.stagePeriodId,
    stageLabel: params.stageLabel?.trim() || convention.stageLabel,
    scheduleChangeRequest: {
      requestedSchedule,
      previousSchedule: normalizeStageSchedule(convention.schedule),
      requestedAt: now,
      requestedByRole: "secretariat",
      requestedByLabel: params.byName.trim() || "Établissement",
      note,
      source: "staff",
    },
    updatedAt: now,
  };
  next = pushHistory(
    next,
    params.byName.trim() || "Établissement",
    "AVENANT_PROPOSE_ETABLISSEMENT",
    `${convention.schedule.periodStart}→${convention.schedule.periodEnd} → ${requestedSchedule.periodStart}→${requestedSchedule.periodEnd}`,
  );
  await saveStageConvention(next);
  void notifyStageScheduleChangeRequested(next).catch((e) =>
    console.error("[stages] notify staff amendment (admin):", e),
  );
  void notifyStageAmendmentProposed(next).catch((e) =>
    console.error("[stages] notify staff amendment (parties):", e),
  );
  return { ok: true, convention: next };
}

export async function postStageDiscussionMessage(params: {
  convention: StageConvention;
  authorRole: StageSignerRole | "secretariat";
  authorLabel: string;
  body: string;
}): Promise<{ ok: true; convention: StageConvention; message: StageDiscussionMessage } | { ok: false; error: string }> {
  const text = params.body.trim();
  if (!text) return { ok: false, error: "Message vide." };
  if (text.length > 2000) return { ok: false, error: "Message trop long (2000 caractères max)." };

  const now = new Date().toISOString();
  const message: StageDiscussionMessage = {
    id: stageUid("msg"),
    at: now,
    authorRole: params.authorRole,
    authorLabel: params.authorLabel.trim() || STAGE_SIGNER_ROLE_LABELS[params.authorRole as StageSignerRole] || "Participant",
    body: text,
  };
  const prev = params.convention.discussion?.messages ?? [];
  const next: StageConvention = {
    ...params.convention,
    discussion: { messages: [...prev, message].slice(-200) },
    updatedAt: now,
  };
  await saveStageConvention(next);
  void notifyStageDiscussionMessage(next, message).catch((e) =>
    console.error("[stages] notify discussion message:", e),
  );
  return { ok: true, convention: next, message };
}

export async function postStageDiscussionMessageViaToken(params: {
  token: string;
  body: string;
}): Promise<{ ok: true; convention: StageConvention; message: StageDiscussionMessage } | { ok: false; error: string }> {
  const ref = await getSignTokenRef(params.token);
  if (!ref) return { ok: false, error: "Lien invalide." };
  const convention = await getStageConvention(ref.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  const signature = convention.signatures.find((s) => s.id === ref.signatureId);
  if (!signature || signature.signToken !== params.token) {
    return { ok: false, error: "Signature introuvable." };
  }
  if (!canAccessStageDiscussionViaLink(signature.role)) {
    return { ok: false, error: "Votre rôle n'a pas accès à cette discussion." };
  }
  return postStageDiscussionMessage({
    convention,
    authorRole: signature.role,
    authorLabel: signature.label || STAGE_SIGNER_ROLE_LABELS[signature.role],
    body: params.body,
  });
}

/** Réinitialise toutes les signatures (y compris déjà déposées) et régénère les jetons. */
async function resetAllSignaturesForResign(
  convention: StageConvention,
): Promise<StageConvention> {
  const resetSignatures: StageSignature[] = [];
  for (const sig of convention.signatures) {
    if (sig.signToken) {
      try {
        await deleteSignTokenRef(sig.signToken);
      } catch {
        /* ignore */
      }
    }
    let resetSig: StageSignature = {
      ...sig,
      status: "en_attente",
      signedAt: undefined,
      signedBy: undefined,
      signMethod: undefined,
      signaturePngS3Key: undefined,
      paperUploadS3Key: undefined,
      paperUploadFileName: undefined,
      paperSubmission: undefined,
      paperAppended: undefined,
      reviewStatus: undefined,
      reviewNote: undefined,
      reviewedAt: undefined,
      reviewedBy: undefined,
      signConfirmCode: undefined,
      signConfirmCodeSentAt: undefined,
      signToken: undefined,
      signSecureCode: undefined,
      signSentAt: undefined,
    };
    resetSig = await regenerateSignatureToken(convention.id, resetSig);
    resetSignatures.push(resetSig);
  }
  return {
    ...convention,
    signatures: resetSignatures,
    status: "signatures_pending",
  };
}

/** Validation / refus administratif d'une demande d'avenant (dates / horaires). */
export async function reviewScheduleChangeRequest(params: {
  convention: StageConvention;
  approved: boolean;
  byName: string;
  note?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const req = params.convention.scheduleChangeRequest;
  if (!req?.requestedSchedule) {
    return { ok: false, error: "Aucune demande d'avenant en attente." };
  }

  if (!params.approved) {
    const now = new Date().toISOString();
    let next: StageConvention = {
      ...params.convention,
      scheduleChangeRequest: undefined,
      updatedAt: now,
    };
    next = pushHistory(
      next,
      params.byName,
      "AVENANT_REFUSE",
      params.note?.trim() ||
        `${req.previousSchedule.periodStart}→${req.previousSchedule.periodEnd} conservée`,
    );
    await saveStageConvention(next);
    return { ok: true, convention: next };
  }

  const allowedStatuses = [
    "admin_review",
    "convention_deposited",
    "signatures_pending",
    "signed",
  ] as const;
  if (!allowedStatuses.includes(params.convention.status as (typeof allowedStatuses)[number])) {
    return {
      ok: false,
      error: "La demande ne peut être appliquée dans l'état actuel de la convention.",
    };
  }

  const requestedSchedule = normalizeStageSchedule(req.requestedSchedule);
  const scheduleError = await validateConventionScheduleRules(
    params.convention,
    requestedSchedule,
  );
  if (scheduleError) return { ok: false, error: scheduleError };

  const now = new Date().toISOString();
  let next: StageConvention = {
    ...params.convention,
    schedule: requestedSchedule,
    scheduleChangeRequest: undefined,
    updatedAt: now,
  };
  next = pushHistory(
    next,
    params.byName,
    "AVENANT_APPLIQUE",
    params.note?.trim() ||
      `${req.previousSchedule.periodStart}→${req.previousSchedule.periodEnd} → ${requestedSchedule.periodStart}→${requestedSchedule.periodEnd}`,
  );

  const needsResign =
    params.convention.status === "signatures_pending" || params.convention.status === "signed";

  if (needsResign) {
    next = await resetAllSignaturesForResign(next);
    next = pushHistory(
      next,
      "Système",
      "SIGNATURES_REINITIALISEES",
      "Suite à l'avenant — tous les signataires doivent re-signer.",
    );
  }

  next = await generateAndStoreConventionPdf(next);
  await saveStageConvention(next);

  if (needsResign) {
    void notifyAllStageSignatureRequests(next).catch((e) =>
      console.error("[stages] notify resign after schedule change:", e),
    );
  }
  void import("@/app/lib/stage-absences-sync").then((m) =>
    m.resyncStageAbsencesForConvention(next).then((r) => {
      if (!r.ok) console.warn("[stages] absence stage resync:", r.error);
    }),
  );

  return { ok: true, convention: next };
}

export async function reviewPreconvention(
  convention: StageConvention,
  params: { by: string; byName: string; approved: boolean; note?: string },
): Promise<StageConvention> {
  const now = new Date().toISOString();
  if (!params.approved) {
    const next = pushHistory(
      {
        ...convention,
        status: "admin_rejected",
        adminReview: {
          at: now,
          by: params.by,
          byName: params.byName,
          approved: false,
          note: params.note,
        },
      },
      params.byName,
      "ADMIN_REJET",
      params.note,
    );
    await saveStageConvention(next);
    void notifyStageAdminRejected(next, params.note).catch((e) =>
      console.error("[stages] notify reject:", e),
    );
    return next;
  }

  const validationError = await validateConventionForSubmit(convention);
  if (validationError) {
    throw new Error(validationError);
  }

  let next: StageConvention = {
    ...convention,
    status: "convention_ready",
    adminReview: {
      at: now,
      by: params.by,
      byName: params.byName,
      approved: true,
      note: params.note,
    },
    signatures: await buildDefaultSignatures(convention),
  };
  if (!next.signatures.length) {
    throw new Error("Aucun signataire configuré (vérifiez les e-mails parent, tuteur, professeur principal, direction).");
  }
  if (!next.signatures.some((s) => s.role === "professeur_principal")) {
    throw new Error(
      "Professeur principal introuvable pour cette classe — configurez-le dans Stages → Réglages.",
    );
  }
  next = pushHistory(next, params.byName, "ADMIN_VALIDE");
  next = await generateAndStoreConventionPdf(next);
  next = { ...next, status: "signatures_pending" };
  next = await attachSignTokens(next);
  next = pushHistory(next, "Système", "SIGNATURES_LANCEES");
  await saveStageConvention(next);
  void notifyAllStageSignatureRequests(next).catch((e) =>
    console.error("[stages] notify signatures:", e),
  );
  void import("@/app/lib/stage-absences-sync").then((m) =>
    m.ensureStageAbsencesForConvention(next).then((r) => {
      if (!r.ok) console.warn("[stages] absence stage:", r.error);
    }),
  );
  return next;
}

/** Valide un dépôt PDF et lance les signatures prof référent + direction. */
export async function approveDepositedConvention(
  convention: StageConvention,
  params: { by: string; byName: string; note?: string },
): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  if (convention.status !== "convention_deposited") {
    return { ok: false, error: "Cette convention n'est pas en attente de validation PDF." };
  }

  let prepared = await ensureConventionReferent(convention);
  const principal = await resolvePrincipalSignerForClass(
    prepared.student.className,
    prepared.schoolYear,
  );
  if (!principal?.email?.trim()) {
    return {
      ok: false,
      error:
        "Professeur principal introuvable pour cette classe — configurez-le dans Stages → Réglages.",
    };
  }
  const directionEmail = await resolveStagesDirectionEmail(
    prepared.student.level,
    prepared.student.className,
  );
  if (!directionEmail) {
    return {
      ok: false,
      error:
        "E-mail direction introuvable — renseignez la direction stages pour ce cycle (Paramètres → Notifications) ou l’e-mail du directeur de l’établissement.",
    };
  }

  const signatures = await buildDepositedConventionSignatures(prepared);
  const roles = new Set(signatures.map((s) => s.role));
  if (!roles.has("professeur_principal") || !roles.has("direction")) {
    return {
      ok: false,
      error: "Impossible de préparer les signatures professeur principal + direction.",
    };
  }

  const now = new Date().toISOString();
  let next: StageConvention = {
    ...prepared,
    status: "convention_ready",
    adminReview: {
      at: now,
      by: params.by,
      byName: params.byName,
      approved: true,
      note: params.note,
    },
    signatures,
  };
  next = pushHistory(next, params.byName, "CONVENTION_PDF_VALIDEE", params.note);
  next = { ...next, status: "signatures_pending" };
  next = await attachSignTokens(next);
  next = pushHistory(next, "Système", "SIGNATURES_LANCEES", `${signatures.length} signataire(s)`);
  await saveStageConvention(next);
  void notifyAllStageSignatureRequests(next).catch((e) =>
    console.error("[stages] notify signatures deposit:", e),
  );
  void import("@/app/lib/stage-absences-sync").then((m) =>
    m.ensureStageAbsencesForConvention(next).then((r) => {
      if (!r.ok) console.warn("[stages] absence stage:", r.error);
    }),
  );
  return { ok: true, convention: next };
}

export async function applyConventionSignature(params: {
  token: string;
  signerName?: string;
  signaturePngBase64?: string;
  signMethod?: StageSignMethod;
  paperPdfBase64?: string;
  paperFileName?: string;
  /** Code OTP reçu par e-mail (mode code_confirm). */
  confirmCode?: string;
}): Promise<
  | { ok: true; convention: StageConvention }
  | { ok: false; error: string }
> {
  const ref = await getSignTokenRef(params.token);
  if (!ref) return { ok: false, error: "Lien invalide." };

  const convention = await getStageConvention(ref.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  if (isStageConventionCancelled(convention)) {
    return { ok: false, error: STAGE_CANCELLED_PUBLIC_MESSAGE };
  }

  const sig = convention.signatures.find((s) => s.id === ref.signatureId);
  if (!sig) return { ok: false, error: "Signature introuvable." };
  if (sig.signToken !== params.token) {
    return { ok: false, error: "Ce lien n'est plus valable. Utilisez le dernier e-mail reçu." };
  }
  if (convention.companyChangeRequest) {
    return { ok: false, error: COMPANY_CHANGE_PENDING_ERROR };
  }
  if (convention.scheduleChangeRequest) {
    return {
      ok: false,
      error:
        "Une demande d'avenant (dates / horaires) est en attente de validation administrative. La signature est suspendue jusqu'à décision.",
    };
  }
  if (sig.status === "signe" && sig.reviewStatus !== "rejected") {
    return { ok: false, error: "Déjà signé." };
  }

  const signMethod: StageSignMethod =
    params.signMethod ??
    (params.paperPdfBase64 ? "paper_upload" : params.signaturePngBase64 ? "touch" : "code_confirm");
  // La valeur vient du navigateur : un mode inconnu sauterait toutes les vérifications.
  if (!["code_confirm", "touch", "paper_upload"].includes(signMethod)) {
    return { ok: false, error: "Mode de signature invalide." };
  }

  if (signMethod === "paper_upload" && !canStageSignerUsePaperUpload(sig.role)) {
    return {
      ok: false,
      error: "La signature papier est réservée au tuteur / RH en entreprise.",
    };
  }

  if (isExternalStageSignerRole(sig.role)) {
    if (signMethod === "touch" && !params.signaturePngBase64?.trim()) {
      return { ok: false, error: "Dessinez votre signature dans le cadre prévu." };
    }
    if (signMethod === "paper_upload" && !params.paperPdfBase64?.trim()) {
      return { ok: false, error: "Déposez le PDF signé." };
    }
    if (signMethod === "code_confirm") {
      const pending = sig.signConfirmCode;
      const sentAt = sig.signConfirmCodeSentAt;
      if (!pending || !sentAt) {
        return {
          ok: false,
          error: "Demandez d'abord un code e-mail (bouton Valider ma signature).",
        };
      }
      const age = Date.now() - new Date(sentAt).getTime();
      if (age > SIGN_CONFIRM_TTL_MS) {
        return { ok: false, error: "Code expiré. Demandez un nouveau code." };
      }
      const expected = pending.replace(/\D/g, "");
      const given = String(params.confirmCode ?? "").replace(/\D/g, "").trim();
      if (!given || expected !== given) {
        return { ok: false, error: "Code incorrect." };
      }
    }
  }

  // Document papier : ne compte qu'après vérification par l'établissement.
  if (signMethod === "paper_upload") {
    const blocker = paperSubmissionBlocker(convention, sig);
    if (blocker) return { ok: false, error: blocker };
    const raw = parsePaperUploadBase64(params.paperPdfBase64 ?? "");
    if (!raw) return { ok: false, error: "Fichier PDF ou image invalide." };
    return submitPaperSignature({
      conventionId: convention.id,
      signatureId: sig.id,
      files: [{ name: params.paperFileName?.trim() || "convention-signee.pdf", bytes: raw }],
      channel: "web",
      signerName: params.signerName?.trim() || sig.label,
    });
  }

  let signaturePngS3Key = sig.signaturePngS3Key;

  if (signMethod === "touch" && params.signaturePngBase64) {
    const png = parseExternalSignaturePng(params.signaturePngBase64);
    if (!png) return { ok: false, error: "Image de signature invalide." };
    signaturePngS3Key = await saveExternalSignaturePng(convention.id, sig.id, png);
  }

  // Signature déposée = acceptée d'office (pas de validation admin).
  const reviewStatus = "accepted" as const;

  const now = new Date().toISOString();
  const updatedSig: StageSignature = {
    ...sig,
    status: "signe",
    signedAt: now,
    signedBy: params.signerName?.trim() || sig.label,
    signMethod,
    signaturePngS3Key,
    // Un document resté en attente est abandonné si la personne signe autrement.
    paperSubmission: undefined,
    paperAppended: undefined,
    paperUploadS3Key: undefined,
    paperUploadFileName: undefined,
    reviewStatus,
    reviewNote: undefined,
    reviewedAt: now,
    reviewedBy: params.signerName?.trim() || sig.label,
    signConfirmCode: undefined,
    signConfirmCodeSentAt: undefined,
  };
  const signatures = convention.signatures.map((s) => (s.id === sig.id ? updatedSig : s));

  const allValidated = conventionAllSignaturesValidated(signatures);
  let next: StageConvention = {
    ...convention,
    signatures,
    status: allValidated ? "signed" : "signatures_pending",
    updatedAt: now,
  };
  next = pushHistory(next, params.signerName || sig.label, "SIGNATURE", `${sig.role}:${signMethod}`);

  if (isScoliaGeneratedConventionPdf(next)) {
    // Préconvention en ligne : régénère les cases (preuve code e-mail, plus d'« En attente » figé).
    next = await generateAndStoreConventionPdf(next);
  } else if (roleStampsPdf(sig.role) && signMethod === "touch") {
    const stamp = await stampSignatureOnConventionPdf({
      convention: next,
      role: sig.role,
      drawnPngBase64: params.signaturePngBase64,
    });
    if (!stamp.ok) return { ok: false, error: stamp.error };
  } else if (roleStampsPdf(sig.role) && signMethod === "code_confirm") {
    // Direction / prof : paraphe image si disponible ; sinon preuve texte (code e-mail).
    if (sig.role === "direction" || sig.role === "professeur_referent" || sig.role === "professeur_principal") {
      const stamp = await stampSignatureOnConventionPdf({
        convention: next,
        role: sig.role,
      });
      if (!stamp.ok) {
        const ann = await annotateSignatureStatusOnConventionPdf({
          convention: next,
          signature: updatedSig,
        });
        if (!ann.ok) console.warn("[stages] annotate preuve signature:", ann.error);
      }
    } else {
      const ann = await annotateSignatureStatusOnConventionPdf({
        convention: next,
        signature: updatedSig,
      });
      if (!ann.ok) console.warn("[stages] annotate preuve signature:", ann.error);
    }
  }

  await saveStageConvention(next);
  if (allValidated) {
    void import("@/app/lib/stage-eleve-dossier-filing").then((m) =>
      m.finalizeSignedConventionDestinations(next).catch((e) =>
        console.error("[stages] finalize destinations:", e),
      ),
    );
    void notifyStageFullySigned(next).catch((e) => console.error("[stages] notify signed:", e));
  }
  return { ok: true, convention: next };
}

async function regenerateSignatureToken(
  conventionId: string,
  sig: StageSignature,
): Promise<StageSignature> {
  const token = generateStageToken();
  const ref: StageSignTokenRef = {
    conventionId,
    signatureId: sig.id,
    role: sig.role,
    createdAt: new Date().toISOString(),
  };
  await saveSignTokenRef(token, ref);
  return {
    ...sig,
    signToken: token,
    signSecureCode: undefined,
    signConfirmCode: undefined,
    signConfirmCodeSentAt: undefined,
    signSentAt: new Date().toISOString(),
  };
}

/** Génère et envoie le code OTP pour le mode « Code e-mail » (au moment du Valider). */
export async function requestSignConfirmCode(
  token: string,
): Promise<
  | { ok: true; sent: boolean; reason?: string }
  | { ok: false; error: string }
> {
  const ref = await getSignTokenRef(token);
  if (!ref) return { ok: false, error: "Lien invalide." };

  const convention = await getStageConvention(ref.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };

  const sig = convention.signatures.find((s) => s.id === ref.signatureId);
  if (!sig) return { ok: false, error: "Signature introuvable." };
  if (sig.signToken !== token) {
    return { ok: false, error: "Ce lien n'est plus valable. Utilisez le dernier e-mail reçu." };
  }
  if (convention.companyChangeRequest) {
    return { ok: false, error: COMPANY_CHANGE_PENDING_ERROR };
  }
  if (convention.scheduleChangeRequest) {
    return {
      ok: false,
      error:
        "Une demande d'avenant est en attente. Impossible d'envoyer un code pour le moment.",
    };
  }
  if (sig.status === "signe" && sig.reviewStatus !== "rejected") {
    return { ok: false, error: "Déjà signé." };
  }

  const to = sig.signEmail?.trim();
  if (!to || !isValidEmail(to)) {
    return { ok: false, error: "Aucune adresse e-mail associée à cette signature." };
  }

  const code = generateStageSecureCode();
  const now = new Date().toISOString();
  const next: StageConvention = {
    ...convention,
    signatures: convention.signatures.map((s) =>
      s.id === sig.id
        ? { ...s, signConfirmCode: code, signConfirmCodeSentAt: now }
        : s,
    ),
    updatedAt: now,
  };
  await saveStageConvention(next);

  const mail = await notifyStageSignConfirmCode({
    to,
    studentName: `${convention.student.firstName} ${convention.student.lastName}`.trim(),
    roleLabel: STAGE_SIGNER_ROLE_LABELS[sig.role],
    code,
  });

  return {
    ok: true,
    sent: mail.sent,
    reason: !mail.sent && "reason" in mail ? String(mail.reason) : undefined,
  };
}

async function issuePendingSignatory(
  conventionId: string,
  role: StageSignerRole,
  email: string,
  label?: string,
): Promise<StageSignature> {
  const token = generateStageToken();
  const sig: StageSignature = {
    id: stageUid("sig"),
    role,
    label: label?.trim() || STAGE_SIGNER_ROLE_LABELS[role],
    status: "en_attente",
    signEmail: email.trim(),
    signToken: token,
    signSentAt: new Date().toISOString(),
  };
  await saveSignTokenRef(token, {
    conventionId,
    signatureId: sig.id,
    role,
    createdAt: new Date().toISOString(),
  });
  return sig;
}

/**
 * Après délégation / ajout d'un référent alors que les signatures sont en cours :
 * crée ou met à jour le signataire professeur_referent et envoie le mail.
 */
export async function syncProfReferentSignatory(
  convention: StageConvention,
  params: { name: string; email: string; userId?: string; byName: string },
): Promise<StageConvention> {
  const email = params.email.trim().toLowerCase();
  if (!email || !isValidEmail(email)) return convention;
  if (convention.status !== "signatures_pending" && convention.status !== "convention_ready") {
    return convention;
  }

  const now = new Date().toISOString();
  let withTeacher: StageConvention = {
    ...convention,
    teacherReferent: {
      name: params.name.trim(),
      email,
      userId: params.userId,
    },
    updatedAt: now,
  };

  const existing = withTeacher.signatures.find((s) => s.role === "professeur_referent");
  if (existing?.status === "signe") {
    await saveStageConvention(withTeacher);
    return withTeacher;
  }

  if (existing?.signToken) {
    await deleteSignTokenRef(existing.signToken);
  }

  const token = generateStageToken();
  const signatureId = existing?.id ?? stageUid("sig");
  await saveSignTokenRef(token, {
    conventionId: withTeacher.id,
    signatureId,
    role: "professeur_referent",
    createdAt: now,
  });

  const nextSig: StageSignature = {
    id: signatureId,
    role: "professeur_referent",
    label: params.name.trim() || STAGE_SIGNER_ROLE_LABELS.professeur_referent,
    status: "en_attente",
    signEmail: email,
    signToken: token,
    signSentAt: now,
  };

  const signatures = existing
    ? withTeacher.signatures.map((s) => (s.id === existing.id ? nextSig : s))
    : [...withTeacher.signatures, nextSig];

  let next: StageConvention = {
    ...withTeacher,
    signatures,
    status: "signatures_pending",
  };
  next = pushHistory(next, params.byName, "SIGNATAIRE_REFERENT_AJOUTE", email);
  await saveStageConvention(next);
  void notifyStageSignatureRequest(next, nextSig).catch((e) =>
    console.error("[stages] notify referent sync:", e),
  );
  return next;
}

export async function addConventionSignatory(params: {
  conventionId: string;
  role: StageSignerRole;
  email: string;
  name?: string;
  byName: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  if (convention.status !== "signatures_pending" && convention.status !== "signed") {
    if (convention.status !== "convention_ready") {
      return { ok: false, error: "Ajout possible uniquement pendant le circuit de signatures." };
    }
  }

  const email = params.email.trim().toLowerCase();
  if (!email || !isValidEmail(email)) return { ok: false, error: "E-mail invalide." };

  const allowed: StageSignerRole[] = [
    "professeur_referent",
    "professeur_principal",
    "direction",
    "parent",
    "parent_2",
    "tuteur_entreprise",
    "rh_entreprise",
    "administratif",
  ];
  if (!allowed.includes(params.role)) {
    return { ok: false, error: "Rôle de signature non autorisé." };
  }

  const duplicatePending = convention.signatures.find(
    (s) =>
      s.role === params.role &&
      s.status === "en_attente" &&
      s.signEmail?.trim().toLowerCase() === email,
  );
  if (duplicatePending) {
    return { ok: false, error: "Ce signataire est déjà en attente pour ce rôle." };
  }

  const sig = await issuePendingSignatory(
    convention.id,
    params.role,
    email,
    params.name?.trim() || STAGE_SIGNER_ROLE_LABELS[params.role],
  );

  let next: StageConvention = {
    ...convention,
    signatures: [...convention.signatures, sig],
    status: "signatures_pending",
    updatedAt: new Date().toISOString(),
  };
  if (params.role === "professeur_referent") {
    next = {
      ...next,
      teacherReferent: {
        name: params.name?.trim() || next.teacherReferent.name || sig.label,
        email,
        userId: next.teacherReferent.userId,
      },
    };
  }
  next = pushHistory(next, params.byName, "SIGNATAIRE_AJOUTE", `${params.role}:${email}`);
  await saveStageConvention(next);
  void notifyStageSignatureRequest(next, sig).catch((e) =>
    console.error("[stages] notify add signatory:", e),
  );
  return { ok: true, convention: next };
}

export async function removeConventionSignatory(params: {
  conventionId: string;
  signatureId: string;
  byName: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };

  const sig = convention.signatures.find((s) => s.id === params.signatureId);
  if (!sig) return { ok: false, error: "Signature introuvable." };
  if (sig.status === "signe" && sig.reviewStatus !== "rejected") {
    return {
      ok: false,
      error: "Impossible de retirer une signature déjà validée. Utilisez le refus si besoin.",
    };
  }

  if (sig.signToken) await deleteSignTokenRef(sig.signToken);

  const signatures = convention.signatures.filter((s) => s.id !== sig.id);
  if (signatures.length === 0) {
    return { ok: false, error: "Il doit rester au moins un signataire." };
  }

  const allValidated = conventionAllSignaturesValidated(signatures);
  let next: StageConvention = {
    ...convention,
    signatures,
    status: allValidated ? "signed" : "signatures_pending",
    updatedAt: new Date().toISOString(),
  };
  next = pushHistory(next, params.byName, "SIGNATAIRE_RETIRE", `${sig.role}:${sig.signEmail || sig.id}`);
  if (allValidated && isScoliaGeneratedConventionPdf(next)) {
    next = await generateAndStoreConventionPdf(next);
  }
  await saveStageConvention(next);
  if (allValidated) {
    void import("@/app/lib/stage-eleve-dossier-filing").then((m) =>
      m.finalizeSignedConventionDestinations(next).catch((e) =>
        console.error("[stages] finalize destinations:", e),
      ),
    );
  }
  return { ok: true, convention: next };
}

/** Validation manuelle (ex. papier hors plateforme) — invalide le lien. */
const MANUAL_PAPER_MAX_BYTES = 15 * 1024 * 1024;

export async function markConventionSignatureManual(params: {
  conventionId: string;
  signatureId: string;
  byName: string;
  note?: string;
  /** Document rendu (PDF, JPG ou PNG) — devient le document principal de la convention. */
  paperPdfBase64?: string;
  paperFileName?: string;
  /** Autres signataires dont la signature figure déjà sur ce document. */
  presentOnPaperSignatureIds?: string[];
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  if (isStageConventionCancelled(convention)) {
    return { ok: false, error: "Ce stage a été supprimé." };
  }

  const sig = convention.signatures.find((s) => s.id === params.signatureId);
  if (!sig) return { ok: false, error: "Signature introuvable." };
  if (sig.status === "signe" && sig.reviewStatus === "accepted") {
    return { ok: false, error: "Déjà signée et validée." };
  }

  // Document rendu à la main (facultatif).
  let paperPdf: Uint8Array | null = null;
  const paperFileName = params.paperFileName?.trim() || "convention-signee.pdf";
  if (params.paperPdfBase64?.trim()) {
    const raw = parsePaperUploadBase64(params.paperPdfBase64);
    if (!raw) return { ok: false, error: "Fichier PDF ou image invalide." };
    if (raw.length > MANUAL_PAPER_MAX_BYTES) {
      return { ok: false, error: "Fichier trop lourd (15 Mo maximum)." };
    }
    paperPdf = await normalizePaperUploadToPdf(raw);
    if (!paperPdf) {
      return { ok: false, error: "Fichier non accepté : PDF, JPG ou PNG uniquement." };
    }
    // Vérifie que le PDF s'ouvre (chiffré / abîmé) AVANT tout effet de bord.
    try {
      const { PDFDocument } = await import("pdf-lib");
      await PDFDocument.load(paperPdf);
    } catch {
      return {
        ok: false,
        error: "Ce PDF ne peut pas être ouvert (protégé ou abîmé). Enregistrez-le à nouveau ou envoyez une photo.",
      };
    }
  }

  // Signatures déjà présentes sur le papier : seulement avec un document, jamais la ligne elle-même.
  const knownIds = new Set(convention.signatures.map((s) => s.id));
  const presentIds = new Set(
    paperPdf
      ? (params.presentOnPaperSignatureIds ?? []).filter((id) => id !== sig.id && knownIds.has(id))
      : [],
  );

  const now = new Date().toISOString();
  let paperUploadS3Key: string | undefined;
  if (paperPdf) {
    paperUploadS3Key = await savePaperSignedPdf(
      convention.id,
      sig.id,
      paperFileName,
      Buffer.from(paperPdf),
    );
  }

  const othersMarked: StageSignature[] = [];
  const alreadySignedAlsoOnPaper: StageSignature[] = [];
  const tokensToDelete: string[] = [];
  for (const s of convention.signatures) {
    const markOther = presentIds.has(s.id) && !isStageSignatureFullyValidated(s);
    if ((s.id === sig.id || markOther) && s.signToken) tokensToDelete.push(s.signToken);
    if (markOther) othersMarked.push(s);
    else if (presentIds.has(s.id)) alreadySignedAlsoOnPaper.push(s);
  }

  const signatures = convention.signatures.map((s): StageSignature => {
    if (s.id === sig.id) {
      return {
        ...s,
        status: "signe",
        signedAt: now,
        signedBy: params.byName,
        signMethod: "paper_upload",
        paperUploadS3Key: paperUploadS3Key ?? s.paperUploadS3Key,
        paperUploadFileName: paperPdf ? paperFileName : s.paperUploadFileName,
        paperSubmission: undefined,
        paperAppended: undefined,
        reviewStatus: "accepted",
        reviewNote: params.note?.trim() || "Validée manuellement (papier / hors plateforme)",
        reviewedAt: now,
        reviewedBy: params.byName,
        signToken: undefined,
        signConfirmCode: undefined,
        signConfirmCodeSentAt: undefined,
      };
    }
    if (othersMarked.some((o) => o.id === s.id)) {
      return {
        ...s,
        status: "signe",
        signedAt: now,
        signedBy: s.label,
        signMethod: "paper_upload",
        paperUploadS3Key,
        paperUploadFileName: paperFileName,
        paperSubmission: undefined,
        paperAppended: undefined,
        reviewStatus: "accepted",
        reviewNote: `Signature présente sur le document papier déposé par ${params.byName}`,
        reviewedAt: now,
        reviewedBy: params.byName,
        signToken: undefined,
        signConfirmCode: undefined,
        signConfirmCodeSentAt: undefined,
      };
    }
    return s;
  });

  const allValidated = conventionAllSignaturesValidated(signatures);
  let next: StageConvention = {
    ...convention,
    signatures,
    status: allValidated ? "signed" : "signatures_pending",
    updatedAt: now,
  };
  next = pushHistory(next, params.byName, "SIGNATURE_MANUELLE", sig.role);
  for (const o of othersMarked) {
    next = pushHistory(next, params.byName, "SIGNATURE_SUR_PAPIER", o.role);
  }
  for (const o of alreadySignedAlsoOnPaper) {
    next = pushHistory(next, params.byName, "SIGNATURE_AUSSI_SUR_PAPIER", o.role);
  }

  if (paperPdf) {
    // Page « Validation et signatures » seulement s'il reste des signatures hors de ce papier.
    const covered = new Set([sig.id, ...presentIds]);
    const needsAnnex =
      !allValidated || signatures.some((s) => s.status === "signe" && !covered.has(s.id));
    // Copie de secours du document actuel avant remplacement (mauvais fichier déposé…).
    const backupKey = await backupConventionPdf(next).catch((e) => {
      console.warn("[stages] copie de secours PDF:", e);
      return null;
    });
    if (backupKey) {
      next = pushHistory(next, params.byName, "PDF_COPIE_SECOURS", backupKey);
    }
    const adopted = await adoptPaperSignedPdfAsConventionBase({
      convention: next,
      paperPdfBytes: paperPdf,
      fileName: paperFileName,
      withAnnex: needsAnnex,
    });
    if (!adopted.ok) return { ok: false, error: adopted.error };
    next = pushHistory(
      adopted.convention,
      params.byName,
      "PDF_PAPIER_ADOPTE",
      needsAnnex
        ? "Document principal = papier rendu + annexe signatures"
        : "Document principal = papier rendu (toutes les signatures présentes)",
    );
    if (needsAnnex) await syncElectronicSignaturesOntoConventionPdf(next);
    // Exemplaires déjà validés avant ce remplacement : ils restent à la suite.
    await rewriteStoredPaperCopies(next);
  } else if (isScoliaGeneratedConventionPdf(next)) {
    next = await generateAndStoreConventionPdf(next);
  } else {
    const updated = signatures.find((s) => s.id === sig.id);
    if (updated) {
      const ann = await annotateSignatureStatusOnConventionPdf({
        convention: next,
        signature: updated,
      });
      if (!ann.ok) console.warn("[stages] annotate preuve manuelle:", ann.error);
    }
  }
  for (const t of tokensToDelete) await deleteSignTokenRef(t);
  await saveStageConvention(next);
  if (allValidated) {
    void import("@/app/lib/stage-eleve-dossier-filing").then((m) =>
      m.finalizeSignedConventionDestinations(next).catch((e) =>
        console.error("[stages] finalize destinations:", e),
      ),
    );
    void notifyStageFullySigned(next).catch((e) => console.error("[stages] notify signed:", e));
  }
  return { ok: true, convention: next };
}

export async function reviewConventionSignature(params: {
  conventionId: string;
  signatureId: string;
  accepted: boolean;
  by: string;
  byName: string;
  note?: string;
}): Promise<
  | { ok: true; convention: StageConvention }
  | { ok: false; error: string }
> {
  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };

  const sig = convention.signatures.find((s) => s.id === params.signatureId);
  if (!sig) return { ok: false, error: "Signature introuvable." };
  if (sig.reviewStatus !== "pending") {
    return { ok: false, error: "Cette signature n'est pas en attente de validation." };
  }

  const now = new Date().toISOString();

  if (params.accepted) {
    const signatures = convention.signatures.map((s) =>
      s.id === sig.id
        ? {
            ...s,
            reviewStatus: "accepted" as const,
            reviewNote: params.note,
            reviewedAt: now,
            reviewedBy: params.byName,
          }
        : s,
    );
    const allValidated = conventionAllSignaturesValidated(signatures);
    let next: StageConvention = {
      ...convention,
      signatures,
      status: allValidated ? "signed" : "signatures_pending",
      updatedAt: now,
    };
    next = pushHistory(next, params.byName, "SIGNATURE_ACCEPTEE", sig.role);
    if (allValidated && isScoliaGeneratedConventionPdf(next)) {
      next = await generateAndStoreConventionPdf(next);
    }
    await saveStageConvention(next);
    if (allValidated) {
      void import("@/app/lib/stage-eleve-dossier-filing").then((m) =>
        m.finalizeSignedConventionDestinations(next).catch((e) =>
          console.error("[stages] finalize destinations:", e),
        ),
      );
      void notifyStageFullySigned(next).catch((e) => console.error("[stages] notify signed:", e));
    }
    return { ok: true, convention: next };
  }

  let resetSig: StageSignature = {
    ...sig,
    status: "en_attente",
    signedAt: undefined,
    signedBy: undefined,
    signMethod: undefined,
    signaturePngS3Key: undefined,
    paperUploadS3Key: undefined,
    paperUploadFileName: undefined,
    reviewStatus: "rejected",
    reviewNote: params.note,
    reviewedAt: now,
    reviewedBy: params.byName,
  };
  resetSig = await regenerateSignatureToken(convention.id, resetSig);
  resetSig = {
    ...resetSig,
    status: "en_attente",
    reviewStatus: undefined,
    reviewNote: undefined,
    reviewedAt: undefined,
    reviewedBy: undefined,
  };

  const signatures = convention.signatures.map((s) => (s.id === sig.id ? resetSig : s));
  let next: StageConvention = {
    ...convention,
    signatures,
    status: "signatures_pending",
    updatedAt: now,
  };
  next = pushHistory(next, params.byName, "SIGNATURE_REFUSEE", params.note || sig.role);
  await saveStageConvention(next);
  void notifyStageSignatureRejected(next, resetSig, params.note).catch((e) =>
    console.error("[stages] notify signature rejected:", e),
  );
  return { ok: true, convention: next };
}

/**
 * Refuse une signature déjà déposée (papier tuteur inclus) et renvoie un nouveau lien
 * pour re-signer. Met à jour le PDF (revient au PDF ScolIA si le scan papier est retiré).
 */
export async function revokeConventionSignature(params: {
  conventionId: string;
  signatureId: string;
  byName: string;
  note?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };

  const sig = convention.signatures.find((s) => s.id === params.signatureId);
  if (!sig) return { ok: false, error: "Signature introuvable." };
  if (sig.status !== "signe") {
    return { ok: false, error: "Cette signature n'est pas encore déposée." };
  }

  const now = new Date().toISOString();
  let resetSig: StageSignature = {
    ...sig,
    status: "en_attente",
    signedAt: undefined,
    signedBy: undefined,
    signMethod: undefined,
    signaturePngS3Key: undefined,
    paperUploadS3Key: undefined,
    paperUploadFileName: undefined,
    paperSubmission: undefined,
    paperAppended: undefined,
    reviewStatus: undefined,
    reviewNote: undefined,
    reviewedAt: undefined,
    reviewedBy: undefined,
    signConfirmCode: undefined,
    signConfirmCodeSentAt: undefined,
  };
  resetSig = await regenerateSignatureToken(convention.id, resetSig);

  const signatures = convention.signatures.map((s) => (s.id === sig.id ? resetSig : s));
  let next: StageConvention = {
    ...convention,
    signatures,
    status: "signatures_pending",
    updatedAt: now,
  };
  next = pushHistory(
    next,
    params.byName,
    "SIGNATURE_REVOQUEE",
    params.note?.trim() || `${sig.role} — nouvelle signature demandée`,
  );

  next = await rebuildConventionPdfAfterSignatureRevoke(next, sig);
  await saveStageConvention(next);
  void notifyStageSignatureRejected(next, resetSig, params.note).catch((e) =>
    console.error("[stages] notify signature revoke:", e),
  );
  return { ok: true, convention: next };
}

/** Reconstruit le PDF après révocation d'une signature (papier ou électronique). */
async function rebuildConventionPdfAfterSignatureRevoke(
  convention: StageConvention,
  revoked: StageSignature,
): Promise<StageConvention> {
  const remainingPaper = convention.signatures.find(
    (s) =>
      s.status === "signe" &&
      s.signMethod === "paper_upload" &&
      !s.paperAppended &&
      Boolean(s.paperUploadS3Key),
  );

  if (remainingPaper?.paperUploadS3Key) {
    try {
      const { GetObjectCommand } = await import("@aws-sdk/client-s3");
      const { getTenantDataS3Client } = await import("@/app/lib/s3-clients");
      const { getBucketName } = await import("@/app/lib/s3-storage");
      const s3 = await getTenantDataS3Client();
      const obj = await s3.send(
        new GetObjectCommand({
          Bucket: await getBucketName(),
          Key: remainingPaper.paperUploadS3Key,
        }),
      );
      const raw = await obj.Body?.transformToByteArray();
      if (raw?.length) {
        const normalized = await normalizePaperUploadToPdf(Buffer.from(raw));
        if (normalized) {
          const adopted = await adoptPaperSignedPdfAsConventionBase({
            convention,
            paperPdfBytes: normalized,
            fileName: remainingPaper.paperUploadFileName || "convention-signee.pdf",
          });
          if (adopted.ok) {
            await syncElectronicSignaturesOntoConventionPdf(adopted.convention);
            await rewriteStoredPaperCopies(adopted.convention);
            return adopted.convention;
          }
        }
      }
    } catch (err) {
      console.warn("[stages] rebuild papier apres revoke:", err);
    }
  }

  const hadPaperBase =
    isPaperBasedConventionPdf(convention) || revoked.signMethod === "paper_upload";
  if (hadPaperBase || isScoliaGeneratedConventionPdf(convention)) {
    const forRegen: StageConvention = {
      ...convention,
      uploadedPdf: convention.uploadedPdf
        ? { ...convention.uploadedPdf, source: "scolia_generated" }
        : undefined,
    };
    if (forRegen.history.some((h) => h.action === "ADMIN_VALIDE")) {
      return generateAndStoreConventionPdf(forRegen);
    }
  }

  // Document déposé : on retire l'exemplaire révoqué en refaisant les pages ajoutées.
  if (revoked.paperAppended) await rewriteStoredPaperCopies(convention);
  return convention;
}

export async function createPublicPreconventionDraft(student: {
  firstName: string;
  lastName: string;
  className: string;
  level: string;
  dateNaissance?: string;
  email?: string;
  parent1Email?: string;
  parent2Email?: string;
  parentEmail?: string;
  matchedEleveIne?: string;
  stagePeriodId?: string;
  stageLabel?: string;
  periodStart?: string;
  periodEnd?: string;
}): Promise<{ convention: StageConvention; studentLink: string }> {
  const now = new Date().toISOString();
  const parent1 =
    student.parent1Email?.trim() ||
    student.parentEmail?.trim() ||
    undefined;
  const parent2 = student.parent2Email?.trim() || undefined;
  let schedule = defaultStageSchedule("uniform_week");
  if (student.periodStart && student.periodEnd) {
    schedule = {
      ...schedule,
      periodStart: student.periodStart,
      periodEnd: student.periodEnd,
    };
  }
  const dateNaissance = normalizeEleveDateNaissance(student.dateNaissance ?? "") || undefined;
  // Moins de 15 ans : plafond 30 h/sem → 08–12 / 13–15 (6 h × 5 = 30 h).
  if (dateNaissance) {
    const age = ageInYearsAt(dateNaissance, schedule.periodStart);
    if (age != null && age < 15) {
      const under15Template = {
        hasLunchBreak: true as const,
        morningStart: "08:00",
        morningEnd: "12:00",
        afternoonStart: "13:00",
        afternoonEnd: "15:00",
      };
      schedule = {
        ...schedule,
        presenceWeekdays: [...STAGE_DEFAULT_WEEKDAYS],
        days: buildUniformWeekDays(under15Template, STAGE_DEFAULT_WEEKDAYS),
      };
    }
  }
  let convention: StageConvention = {
    id: stageUid("conv"),
    schoolYear: currentStageSchoolYear(),
    status: "draft",
    internshipKind: "stage_observation",
    stagePeriodId: student.stagePeriodId?.trim() || undefined,
    stageLabel: student.stageLabel?.trim() || undefined,
    student: {
      firstName: student.firstName.trim(),
      lastName: student.lastName.trim(),
      className: student.className.trim(),
      level: inferStudentLevelFromClass(student.className),
      dateNaissance,
      email: sanitizeElevePersonalEmail(student.email),
      parent1Email: parent1,
      parent2Email: parent2,
      parentEmail: parent1,
    },
    parentSignerEmail: parent1,
    parent2SignerEmail: parent2,
    company: {
      name: "",
      address: "",
      postalCode: "",
      city: "",
      activity: "",
      tutorName: "",
      tutorEmail: "",
    },
    schedule,
    teacherReferent: { name: "", email: "" },
    signatures: [],
    createdAt: now,
    updatedAt: now,
    createdBy: {
      role: "eleve",
      name: `${student.firstName} ${student.lastName}`.trim(),
    },
    history: [{ at: now, by: `${student.firstName} ${student.lastName}`.trim(), action: "CREATION_PUBLIQUE" }],
    ocrMeta: student.matchedEleveIne
      ? {
          extractedAt: now,
          matchedEleveIne: student.matchedEleveIne,
          matchScore: 100,
        }
      : undefined,
  };
  convention = await ensureClassRegisteredForStages(
    convention.student.className,
    convention.schoolYear,
  ).then(async () => ensureConventionReferent(convention));
  convention = await ensureStudentAccessToken(convention);
  await saveStageConvention(convention);
  const studentLink = `/stages/eleve?token=${encodeURIComponent(convention.studentAccessToken!)}`;
  return { convention, studentLink };
}

/**
 * Enregistrement administratif d'une convention entièrement réalisée hors ScolIA
 * (papier déjà signé). Statut `signed` immédiat, PDF stocké tel quel, aucun circuit
 * de signatures électroniques ni e-mail de demande de signature.
 */
export async function createAdminOfflineSignedConvention(params: {
  by: string;
  byName: string;
  student: {
    firstName: string;
    lastName: string;
    className: string;
    level?: string;
    dateNaissance?: string;
    email?: string;
    matchedEleveIne?: string;
  };
  company: {
    name: string;
    address: string;
    postalCode?: string;
    city?: string;
    siret?: string;
    activity?: string;
    tutorName?: string;
    tutorEmail?: string;
    tutorPhone?: string;
  };
  periodStart: string;
  periodEnd: string;
  internshipKind?: StageInternshipKind;
  stageLabel?: string;
  note?: string;
  pdfBytes: Uint8Array;
  pdfFileName: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const firstName = params.student.firstName.trim();
  const lastName = params.student.lastName.trim();
  const className = params.student.className.trim();
  const companyName = params.company.name.trim();
  const companyAddress = params.company.address.trim();
  const periodStart = params.periodStart.trim().slice(0, 10);
  const periodEnd = params.periodEnd.trim().slice(0, 10);

  if (!firstName || !lastName) {
    return { ok: false, error: "Nom et prénom de l'élève requis." };
  }
  if (!className) {
    return { ok: false, error: "Classe de l'élève requise." };
  }
  if (!companyName) {
    return { ok: false, error: "Raison sociale de l'entreprise requise." };
  }
  if (!companyAddress) {
    return { ok: false, error: "Adresse de l'entreprise requise." };
  }
  if (!/^\d{4}-\d{2}-\d{2}$/.test(periodStart) || !/^\d{4}-\d{2}-\d{2}$/.test(periodEnd)) {
    return { ok: false, error: "Période de stage invalide (format AAAA-MM-JJ)." };
  }
  if (periodEnd < periodStart) {
    return { ok: false, error: "La date de fin doit être postérieure au début." };
  }
  if (!params.pdfBytes?.length) {
    return { ok: false, error: "PDF de la convention signée requis." };
  }
  if (params.pdfBytes.length > 15 * 1024 * 1024) {
    return { ok: false, error: "Le PDF dépasse 15 Mo." };
  }

  const header = Buffer.from(params.pdfBytes.slice(0, 5)).toString("ascii");
  if (!header.startsWith("%PDF")) {
    return { ok: false, error: "Le fichier n'est pas un PDF valide." };
  }

  const now = new Date().toISOString();
  const conventionId = stageUid("conv");
  const safeFileName = (params.pdfFileName || "convention-signee.pdf")
    .replace(/[^a-zA-Z0-9._-]/g, "_")
    .slice(0, 120) || "convention-signee.pdf";
  const s3Key = STAGE_S3.conventionUpload(conventionId, safeFileName);

  const { PutObjectCommand } = await import("@aws-sdk/client-s3");
  const { getTenantDataS3Client } = await import("@/app/lib/s3-clients");
  const { getBucketName } = await import("@/app/lib/s3-storage");
  const s3Client = await getTenantDataS3Client();
  await s3Client.send(
    new PutObjectCommand({
      Bucket: await getBucketName(),
      Key: s3Key,
      Body: Buffer.from(params.pdfBytes),
      ContentType: "application/pdf",
    }),
  );

  const dateNaissance =
    normalizeEleveDateNaissance(params.student.dateNaissance ?? "") || undefined;
  let schedule = defaultStageSchedule("uniform_week");
  schedule = {
    ...schedule,
    periodStart,
    periodEnd,
  };
  if (dateNaissance) {
    const age = ageInYearsAt(dateNaissance, periodStart);
    if (age != null && age < 15) {
      const under15Template = {
        hasLunchBreak: true as const,
        morningStart: "08:00",
        morningEnd: "12:00",
        afternoonStart: "13:00",
        afternoonEnd: "15:00",
      };
      schedule = {
        ...schedule,
        presenceWeekdays: [...STAGE_DEFAULT_WEEKDAYS],
        days: buildUniformWeekDays(under15Template, STAGE_DEFAULT_WEEKDAYS),
      };
    }
  }

  const internshipKind: StageInternshipKind =
    params.internshipKind === "pfmp" ||
    params.internshipKind === "job_ete" ||
    params.internshipKind === "autre"
      ? params.internshipKind
      : "stage_observation";

  let convention: StageConvention = {
    id: conventionId,
    schoolYear: currentStageSchoolYear(),
    status: "signed",
    internshipKind,
    stageLabel: params.stageLabel?.trim() || undefined,
    student: {
      firstName,
      lastName,
      className,
      level: params.student.level?.trim() || inferStudentLevelFromClass(className),
      dateNaissance,
      email: sanitizeElevePersonalEmail(params.student.email),
    },
    company: {
      name: companyName,
      address: companyAddress,
      postalCode: params.company.postalCode?.trim() || undefined,
      city: params.company.city?.trim() || undefined,
      siret: normalizeSiret(params.company.siret) || undefined,
      activity: params.company.activity?.trim() || "—",
      tutorName: params.company.tutorName?.trim() || "—",
      tutorEmail: params.company.tutorEmail?.trim() || "",
      tutorPhone: params.company.tutorPhone?.trim() || undefined,
    },
    schedule,
    teacherReferent: { name: "", email: "" },
    signatures: [],
    createdAt: now,
    updatedAt: now,
    createdBy: {
      role: "staff",
      userId: params.by,
      name: params.byName,
    },
    history: [
      {
        at: now,
        by: params.byName,
        action: "IMPORT_HORS_PLATEFORME",
        note:
          params.note?.trim() ||
          "Convention déjà signée hors plateforme (PDF papier) — aucun circuit de signatures.",
      },
    ],
    uploadedPdf: {
      s3Key,
      fileName: safeFileName,
      uploadedAt: now,
      source: "paper_signed",
    },
    ocrMeta: params.student.matchedEleveIne
      ? {
          extractedAt: now,
          matchedEleveIne: params.student.matchedEleveIne.trim().toUpperCase(),
          matchScore: 100,
          raw: { offlineImport: true },
        }
      : {
          extractedAt: now,
          matchScore: 0,
          raw: { offlineImport: true },
        },
    adminReview: {
      at: now,
      by: params.by,
      byName: params.byName,
      approved: true,
      note: "Import hors plateforme — PDF déjà signé",
    },
  };

  convention = await ensureClassRegisteredForStages(
    convention.student.className,
    convention.schoolYear,
  ).then(async () => ensureConventionReferent(convention));
  convention = await ensureStudentAccessToken(convention);
  await saveStageConvention(convention);

  void import("@/app/lib/stage-eleve-dossier-filing").then((m) =>
    m.finalizeSignedConventionDestinations(convention).catch((e) =>
      console.error("[stages] finalize offline import:", e),
    ),
  );

  return { ok: true, convention };
}

/**
 * Création administrative d'un stage « plateforme » : l'administratif saisit les
 * renseignements (comme une préconvention famille), puis le circuit de signatures
 * numériques est lancé immédiatement (PDF généré + e-mails), sans file admin_review.
 */
export async function createAdminPlatformConvention(params: {
  by: string;
  byName: string;
  student: {
    firstName: string;
    lastName: string;
    className: string;
    level?: string;
    dateNaissance?: string;
    email?: string;
    matchedEleveIne?: string;
  };
  parent1Email?: string;
  parent2Email?: string;
  company: {
    name: string;
    address: string;
    postalCode: string;
    city: string;
    siret?: string;
    activity?: string;
    tutorName: string;
    tutorEmail: string;
    tutorPhone?: string;
    rhExtraSigner?: boolean;
    rhFirstName?: string;
    rhLastName?: string;
    rhEmail?: string;
  };
  schedule?: unknown;
  periodStart?: string;
  periodEnd?: string;
  internshipKind?: StageInternshipKind;
  stageLabel?: string;
  note?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const firstName = params.student.firstName.trim();
  const lastName = params.student.lastName.trim();
  const className = params.student.className.trim();
  const companyName = params.company.name.trim();
  const companyAddress = params.company.address.trim();
  const postalCode = params.company.postalCode.replace(/\s/g, "").trim();
  const city = params.company.city.trim();
  const tutorName = params.company.tutorName.trim();
  const tutorEmail = params.company.tutorEmail.trim().toLowerCase();

  if (!firstName || !lastName) {
    return { ok: false, error: "Nom et prénom de l'élève requis." };
  }
  if (!className) {
    return { ok: false, error: "Classe de l'élève requise." };
  }
  if (!companyName || !companyAddress) {
    return { ok: false, error: "Entreprise d'accueil incomplète (nom et adresse obligatoires)." };
  }
  if (!postalCode || !city) {
    return { ok: false, error: "Indiquez le code postal et la ville de l'entreprise d'accueil." };
  }
  if (!/^\d{5}$/.test(postalCode)) {
    return { ok: false, error: "Code postal invalide : 5 chiffres attendus." };
  }
  if (!tutorName || !tutorEmail) {
    return { ok: false, error: "Tuteur en entreprise obligatoire (nom et e-mail)." };
  }
  if (!isValidEmail(tutorEmail)) {
    return { ok: false, error: "E-mail du tuteur en entreprise invalide." };
  }

  let dateNaissance =
    normalizeEleveDateNaissance(params.student.dateNaissance ?? "") || undefined;
  let studentEmail = sanitizeElevePersonalEmail(params.student.email);
  let parent1 = params.parent1Email?.trim().toLowerCase() || "";
  let parent2 = params.parent2Email?.trim().toLowerCase() || "";
  const matchedIne = params.student.matchedEleveIne?.trim().toUpperCase() || "";

  if (matchedIne) {
    try {
      const eleve = await findEleveByIne(matchedIne);
      if (eleve) {
        if (!dateNaissance) {
          dateNaissance = normalizeEleveDateNaissance(eleve.dateNaissance ?? "") || undefined;
        }
        if (!studentEmail) {
          studentEmail = sanitizeElevePersonalEmail(eleve.email);
        }
        if (!parent1) {
          parent1 =
            String(eleve.parent1Email || eleve.parentEmail || "")
              .trim()
              .toLowerCase() || "";
        }
        if (!parent2) {
          parent2 = String(eleve.parent2Email || "")
            .trim()
            .toLowerCase();
        }
      }
    } catch {
      /* registre optionnel */
    }
  }

  if (!parent1 || !isValidEmail(parent1)) {
    return {
      ok: false,
      error: "Indiquez au moins un e-mail de responsable légal pour la signature.",
    };
  }
  if (parent2 && !isValidEmail(parent2)) {
    return { ok: false, error: "E-mail du responsable légal 2 invalide." };
  }

  let schedule: StageSchedule;
  if (params.schedule != null) {
    schedule = normalizeStageSchedule(params.schedule);
  } else {
    const periodStart = String(params.periodStart || "").trim().slice(0, 10);
    const periodEnd = String(params.periodEnd || "").trim().slice(0, 10);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(periodStart) || !/^\d{4}-\d{2}-\d{2}$/.test(periodEnd)) {
      return { ok: false, error: "Période de stage invalide (format AAAA-MM-JJ)." };
    }
    if (periodEnd < periodStart) {
      return { ok: false, error: "La date de fin doit être postérieure au début." };
    }
    schedule = {
      ...defaultStageSchedule("uniform_week"),
      periodStart,
      periodEnd,
    };
    if (dateNaissance) {
      const age = ageInYearsAt(dateNaissance, periodStart);
      if (age != null && age < 15) {
        schedule = {
          ...schedule,
          presenceWeekdays: [...STAGE_DEFAULT_WEEKDAYS],
          days: buildUniformWeekDays(
            {
              hasLunchBreak: true,
              morningStart: "08:00",
              morningEnd: "12:00",
              afternoonStart: "13:00",
              afternoonEnd: "15:00",
            },
            STAGE_DEFAULT_WEEKDAYS,
          ),
        };
      }
    }
  }

  const internshipKind: StageInternshipKind =
    params.internshipKind === "pfmp" ||
    params.internshipKind === "job_ete" ||
    params.internshipKind === "autre"
      ? params.internshipKind
      : "stage_observation";

  const siret = normalizeSiret(params.company.siret);
  if (siret && siret.length !== 14) {
    return { ok: false, error: "SIRET invalide : 14 chiffres attendus (ou laissez le champ vide)." };
  }

  const rhExtra = Boolean(params.company.rhExtraSigner);
  const now = new Date().toISOString();
  let convention: StageConvention = {
    id: stageUid("conv"),
    schoolYear: currentStageSchoolYear(),
    status: "admin_review",
    internshipKind,
    stageLabel: params.stageLabel?.trim() || undefined,
    student: {
      firstName,
      lastName,
      className,
      level: params.student.level?.trim() || inferStudentLevelFromClass(className),
      dateNaissance,
      email: studentEmail,
      parent1Email: parent1,
      parent2Email: parent2 || undefined,
      parentEmail: parent1,
    },
    parentSignerEmail: parent1,
    parent2SignerEmail: parent2 || undefined,
    company: {
      name: companyName,
      address: companyAddress,
      postalCode,
      city,
      siret: siret || undefined,
      activity: params.company.activity?.trim() || "—",
      tutorName,
      tutorEmail,
      tutorPhone: params.company.tutorPhone?.trim() || undefined,
      rhExtraSigner: rhExtra || undefined,
      rhFirstName: rhExtra ? params.company.rhFirstName?.trim() || undefined : undefined,
      rhLastName: rhExtra ? params.company.rhLastName?.trim() || undefined : undefined,
      rhEmail: rhExtra ? params.company.rhEmail?.trim().toLowerCase() || undefined : undefined,
    },
    schedule,
    teacherReferent: { name: "", email: "" },
    signatures: [],
    createdAt: now,
    updatedAt: now,
    createdBy: {
      role: "staff",
      userId: params.by,
      name: params.byName,
    },
    history: [
      {
        at: now,
        by: params.byName,
        action: "CREATION_ADMIN_PLATEFORME",
        note:
          params.note?.trim() ||
          "Stage créé par l'administratif — lancement du circuit de signatures numériques.",
      },
    ],
    ocrMeta: matchedIne
      ? {
          extractedAt: now,
          matchedEleveIne: matchedIne,
          matchScore: 100,
          raw: { adminPlatformCreate: true },
        }
      : {
          extractedAt: now,
          matchScore: 0,
          raw: { adminPlatformCreate: true },
        },
  };

  await ensureClassRegisteredForStages(convention.student.className, convention.schoolYear);
  convention = sanitizeConventionParents(await ensureConventionReferent(convention));
  convention = await ensureStudentAccessToken(convention);

  try {
    const launched = await reviewPreconvention(convention, {
      by: params.by,
      byName: params.byName,
      approved: true,
      note:
        params.note?.trim() ||
        "Validation immédiate — création administrative plateforme.",
    });
    return { ok: true, convention: launched };
  } catch (e) {
    return {
      ok: false,
      error: e instanceof Error ? e.message : String(e),
    };
  }
}

export async function resolveConventionByStudentToken(token: string) {
  const ref = await getStudentTokenRef(token);
  if (!ref) return null;
  return getStageConvention(ref.conventionId);
}

/** Phrase de confirmation obligatoire côté UI + API pour supprimer un stage. */
export { STAGE_CANCEL_CONFIRM_WORD, STAGE_CANCELLED_PUBLIC_MESSAGE, isStageConventionCancelled };

/**
 * Annule / supprime un stage de A à Z : statut cancelled, signatures neutralisées.
 * Les anciens liens publics affichent une page d'annulation.
 */
export async function cancelStageConvention(params: {
  conventionId: string;
  byName: string;
  note?: string;
  confirmWord: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const confirm = params.confirmWord.trim().toLowerCase();
  if (confirm !== STAGE_CANCEL_CONFIRM_WORD) {
    return {
      ok: false,
      error: `Pour confirmer, tapez exactement « ${STAGE_CANCEL_CONFIRM_WORD} ».`,
    };
  }

  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  if (convention.status === "cancelled") {
    return { ok: false, error: "Ce stage est déjà annulé." };
  }
  if (convention.status === "archived") {
    return { ok: false, error: "Ce stage est archivé et ne peut plus être modifié." };
  }

  const now = new Date().toISOString();
  let next: StageConvention = {
    ...convention,
    status: "cancelled",
    signatures: neutralizeSignaturesForCancel(convention.signatures),
    scheduleChangeRequest: undefined,
    companyChangeRequest: undefined,
    tutorEmailChangeRequest: undefined,
    updatedAt: now,
  };
  next = pushHistory(
    next,
    params.byName,
    "ANNULEE",
    params.note?.trim() || "Stage supprimé par l'administratif — liens de signature invalidés.",
  );
  await saveStageConvention(next);
  return { ok: true, convention: next };
}

/** Statuts d'un dépôt encore en attente de décision de l'administration. */
const STAGE_REFUSABLE_STATUSES: StageConvention["status"][] = [
  "preconvention_submitted",
  "admin_review",
  "admin_rejected",
  "convention_deposited",
];

/**
 * Refus définitif d'un dépôt (doublon, stage non recevable…) avec motif obligatoire.
 * Contrairement à « Demander une modification », le dossier est clos : rien n'est
 * renvoyé à corriger, les liens sont invalidés et la famille reçoit le motif.
 */
export async function refuseStageConvention(params: {
  conventionId: string;
  by: string;
  byName: string;
  reason: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const reason = params.reason.trim();
  if (!reason) return { ok: false, error: "Le motif du refus est obligatoire." };
  if (reason.length > STAGE_REFUSAL_REASON_MAX) {
    return { ok: false, error: `Motif trop long (${STAGE_REFUSAL_REASON_MAX} caractères maximum).` };
  }

  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  if (!STAGE_REFUSABLE_STATUSES.includes(convention.status)) {
    return {
      ok: false,
      error:
        "Seul un dépôt en attente de validation peut être refusé. Pour un stage déjà lancé, utilisez « Supprimer le stage ».",
    };
  }

  const now = new Date().toISOString();
  let next: StageConvention = {
    ...convention,
    status: "cancelled",
    signatures: neutralizeSignaturesForCancel(convention.signatures),
    scheduleChangeRequest: undefined,
    companyChangeRequest: undefined,
    tutorEmailChangeRequest: undefined,
    updatedAt: now,
    adminReview: {
      at: now,
      by: params.by,
      byName: params.byName,
      approved: false,
      note: reason,
      refused: true,
    },
  };
  next = pushHistory(next, params.byName, "ADMIN_REFUS", reason);
  await saveStageConvention(next);
  void notifyStageAdminRefused(next, reason).catch((e) =>
    console.error("[stages] notify refus:", e),
  );
  return { ok: true, convention: next };
}

/** Message des anciens liens publics : motif du refus s'il y en a un. */
export function stageCancelledPublicMessage(convention: StageConvention): string {
  if (convention.status === "cancelled" && convention.adminReview?.refused && convention.adminReview.note) {
    return `Cette demande de stage a été refusée par l'établissement. Motif : ${convention.adminReview.note}`;
  }
  return STAGE_CANCELLED_PUBLIC_MESSAGE;
}

/**
 * Les jetons restent consultables pour afficher « stage annulé » sur les anciens liens,
 * mais les signatures sont neutralisées (plus de signToken côté convention).
 */
function neutralizeSignaturesForCancel(list: StageConvention["signatures"]): StageConvention["signatures"] {
  return list.map((sig) => ({
    ...sig,
    status: "en_attente" as const,
    signedAt: undefined,
    signedBy: undefined,
    signMethod: undefined,
    signaturePngS3Key: undefined,
    paperUploadS3Key: undefined,
    paperUploadFileName: undefined,
    paperSubmission: undefined,
    paperAppended: undefined,
    reviewStatus: undefined,
    reviewNote: undefined,
    reviewedAt: undefined,
    reviewedBy: undefined,
    signConfirmCode: undefined,
    signConfirmCodeSentAt: undefined,
    signToken: undefined,
    signSecureCode: undefined,
    signSentAt: undefined,
  }));
}

export function normalizeConventionInput(raw: unknown, base?: StageConvention): StageConvention {
  const o = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const studentRaw = o.student && typeof o.student === "object" ? (o.student as Record<string, unknown>) : {};
  const companyRaw = o.company && typeof o.company === "object" ? (o.company as Record<string, unknown>) : {};
  const teacherRaw =
    o.teacherReferent && typeof o.teacherReferent === "object"
      ? (o.teacherReferent as Record<string, unknown>)
      : {};

  const str = (v: unknown, fallback = "") => (typeof v === "string" ? v.trim() : fallback);

  return sanitizeConventionParents({
    id: base?.id ?? stageUid("conv"),
    schoolYear: base?.schoolYear ?? str(o.schoolYear),
    status: base?.status ?? "draft",
    internshipKind: (str(o.internshipKind, base?.internshipKind ?? "pfmp") as StageConvention["internshipKind"]),
    student: {
      firstName: str(studentRaw.firstName, base?.student.firstName),
      lastName: str(studentRaw.lastName, base?.student.lastName),
      className: str(studentRaw.className, base?.student.className),
      level: str(studentRaw.level, base?.student.level),
      dateNaissance:
        normalizeEleveDateNaissance(
          str(studentRaw.dateNaissance, base?.student.dateNaissance ?? ""),
        ) || undefined,
      email: sanitizeElevePersonalEmail(str(studentRaw.email, base?.student.email)),
      parent1Email:
        str(studentRaw.parent1Email, base?.student.parent1Email) ||
        str(studentRaw.parentEmail, base?.student.parentEmail) ||
        undefined,
      parent2Email: optionalClearedString(
        "parent2Email" in studentRaw ? studentRaw.parent2Email : undefined,
        "parent2Email" in studentRaw || "parent2SignerEmail" in o
          ? undefined
          : base?.student.parent2Email,
      ),
      parentEmail:
        str(studentRaw.parent1Email, base?.student.parent1Email) ||
        str(studentRaw.parentEmail, base?.student.parentEmail) ||
        undefined,
    },
    studentAccessToken: base?.studentAccessToken,
    offerId: str(o.offerId, base?.offerId) || undefined,
    company: {
      name: str(companyRaw.name, base?.company.name),
      address: str(companyRaw.address, base?.company.address),
      postalCode: str(companyRaw.postalCode, base?.company.postalCode) || undefined,
      city: str(companyRaw.city, base?.company.city) || undefined,
      siret: str(companyRaw.siret, base?.company.siret) || undefined,
      activity: str(companyRaw.activity, base?.company.activity),
      tutorName: str(companyRaw.tutorName, base?.company.tutorName),
      tutorEmail: str(companyRaw.tutorEmail, base?.company.tutorEmail),
      tutorPhone: str(companyRaw.tutorPhone, base?.company.tutorPhone) || undefined,
      rhExtraSigner:
        typeof companyRaw.rhExtraSigner === "boolean"
          ? companyRaw.rhExtraSigner
          : base?.company.rhExtraSigner,
      rhFirstName: str(companyRaw.rhFirstName, base?.company.rhFirstName) || undefined,
      rhLastName: str(companyRaw.rhLastName, base?.company.rhLastName) || undefined,
      rhEmail: str(companyRaw.rhEmail, base?.company.rhEmail) || undefined,
    },
    schedule: normalizeStageSchedule(o.schedule ?? base?.schedule),
    stagePeriodId: str(o.stagePeriodId, base?.stagePeriodId) || undefined,
    stageLabel: str(o.stageLabel, base?.stageLabel) || undefined,
    teacherReferent: {
      name: str(teacherRaw.name, base?.teacherReferent.name),
      email: str(teacherRaw.email, base?.teacherReferent.email),
      userId: str(teacherRaw.userId, base?.teacherReferent.userId) || undefined,
    },
    parentSignerEmail:
      str(o.parentSignerEmail, base?.parentSignerEmail) ||
      str(studentRaw.parent1Email, base?.student.parent1Email) ||
      undefined,
    parent2SignerEmail: optionalClearedString(
      "parent2SignerEmail" in o
        ? o.parent2SignerEmail
        : "parent2Email" in studentRaw
          ? studentRaw.parent2Email
          : undefined,
      "parent2SignerEmail" in o || "parent2Email" in studentRaw
        ? undefined
        : base?.parent2SignerEmail || base?.student.parent2Email,
    ),
    parentEmailVerification: (() => {
      const nextParent =
        str(o.parentSignerEmail, base?.parentSignerEmail) ||
        str(studentRaw.parent1Email, base?.student.parent1Email) ||
        "";
      const prev = base?.parentEmailVerification;
      if (!prev) return undefined;
      if (prev.email.toLowerCase() !== nextParent.toLowerCase()) {
        return { ...prev, verifiedAt: undefined };
      }
      return prev;
    })(),
    tutorEmailChangeRequest: base?.tutorEmailChangeRequest,
    scheduleChangeRequest: base?.scheduleChangeRequest,
    companyChangeRequest: base?.companyChangeRequest,
    discussion: base?.discussion,
    adminReview: base?.adminReview,
    signatures: base?.signatures ?? [],
    createdAt: base?.createdAt ?? new Date().toISOString(),
    updatedAt: new Date().toISOString(),
    createdBy: base?.createdBy ?? { role: "staff", name: "Système" },
    history: base?.history ?? [],
    oneDriveFiling: base?.oneDriveFiling,
    oneDriveFilingPending: base?.oneDriveFilingPending,
    oneDriveFilingError: base?.oneDriveFilingError,
    eleveDossierFiling: base?.eleveDossierFiling,
    eleveDossierFilingPending: base?.eleveDossierFilingPending,
    eleveDossierFilingError: base?.eleveDossierFilingError,
    uploadedPdf: base?.uploadedPdf,
    ocrMeta: base?.ocrMeta,
  });
}
