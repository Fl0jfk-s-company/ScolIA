/**
 * Signature « sur papier » du tuteur / RH (dépôt sur la page de signature ou réponse par
 * e-mail) : le document attend une vérification par l'établissement avant de compter.
 * Une fois validé, il est ajouté à la suite de la convention.
 */
import { GetObjectCommand, PutObjectCommand } from "@aws-sdk/client-s3";
import { getTenantDataS3Client } from "@/app/lib/s3-clients";
import { getBucketName } from "@/app/lib/s3-storage";
import {
  conventionAllSignaturesValidated,
  isStageConventionCancelled,
  stageUid,
  STAGE_S3,
  type StageConvention,
  type StagePaperSubmission,
  type StageSignature,
} from "@/app/lib/stage-types";
import { getStageConvention, saveStageConvention } from "@/app/lib/stage-storage";
import { buildPaperScanPdf, paperKind } from "@/app/lib/stage-paper-scan";
import {
  generateAndStoreConventionPdf,
  isScoliaGeneratedConventionPdf,
  rewriteStoredPaperCopies,
} from "@/app/lib/stage-pdf-store";
import { stageReplyCode } from "@/app/lib/stage-reply-ref";
import { annotateSignatureStatusOnConventionPdf } from "@/app/lib/stage-pdf-sign";
import {
  notifyStageFullySigned,
  notifyStagePaperRefused,
  notifyStagePaperToReview,
} from "@/app/lib/stage-notify";

export function canSubmitPaperSignature(sig: StageSignature): boolean {
  return (
    (sig.role === "tuteur_entreprise" || sig.role === "rh_entreprise") &&
    !(sig.status === "signe" && sig.reviewStatus !== "rejected")
  );
}

/** Motif empêchant de recevoir un document pour ce signataire, ou null. */
export function paperSubmissionBlocker(
  convention: StageConvention,
  sig: StageSignature,
): string | null {
  if (isStageConventionCancelled(convention)) return "Ce stage a été supprimé.";
  if (convention.status !== "signatures_pending") return "Aucune signature n'est attendue sur cette convention.";
  if (convention.companyChangeRequest || convention.scheduleChangeRequest) {
    return "Une modification de la convention attend la validation de l'établissement : la signature est suspendue.";
  }
  if (!canSubmitPaperSignature(sig)) return "Cette signature n'attend pas de document.";
  return null;
}

async function putObject(key: string, body: Uint8Array, contentType: string): Promise<void> {
  const s3 = await getTenantDataS3Client();
  await s3.send(
    new PutObjectCommand({ Bucket: await getBucketName(), Key: key, Body: body, ContentType: contentType }),
  );
}

export async function readStageObject(key: string): Promise<Uint8Array> {
  const s3 = await getTenantDataS3Client();
  const obj = await s3.send(new GetObjectCommand({ Bucket: await getBucketName(), Key: key }));
  const bytes = await obj.Body?.transformToByteArray();
  if (!bytes?.length) throw new Error(`Fichier introuvable : ${key}`);
  return bytes;
}

function withHistory(c: StageConvention, by: string, action: string, note?: string): StageConvention {
  return {
    ...c,
    updatedAt: new Date().toISOString(),
    history: [...c.history, { at: new Date().toISOString(), by, action, note }],
  };
}

/** Enregistre un document reçu ; il remplace un éventuel envoi encore en attente. */
export async function submitPaperSignature(params: {
  conventionId: string;
  signatureId: string;
  files: Array<{ name: string; bytes: Buffer }>;
  channel: "web" | "email";
  signerName?: string;
  fromEmail?: string;
  /** E-mail brut (preuve de réception). */
  rawEmail?: Buffer;
  emailMessageId?: string;
}): Promise<{ ok: true; convention: StageConvention } | { ok: false; error: string }> {
  const scan = await buildPaperScanPdf(params.files.map((f) => f.bytes));
  if (!scan.ok) return scan;

  const initial = await getStageConvention(params.conventionId);
  const initialSig = initial?.signatures.find((s) => s.id === params.signatureId);
  if (!initial || !initialSig) return { ok: false, error: "Signature introuvable." };
  const initialBlocker = paperSubmissionBlocker(initial, initialSig);
  if (initialBlocker) return { ok: false, error: initialBlocker };

  const id = stageUid("paper");
  const key = (name: string) => STAGE_S3.paperSignedUpload(initial.id, initialSig.id, `${id}-${name}`);
  // Les fichiers d'origine sont conservés tels que reçus.
  const originalS3Keys: string[] = [];
  for (const [index, file] of params.files.entries()) {
    const kind = paperKind(file.bytes)!;
    const originalKey = key(`original-${index + 1}.${kind}`);
    await putObject(
      originalKey,
      file.bytes,
      kind === "pdf" ? "application/pdf" : kind === "jpg" ? "image/jpeg" : "image/png",
    );
    originalS3Keys.push(originalKey);
  }
  let emailS3Key: string | undefined;
  if (params.rawEmail?.length) {
    emailS3Key = key("message.eml");
    await putObject(emailS3Key, params.rawEmail, "message/rfc822");
  }
  const s3Key = key("document.pdf");
  await putObject(s3Key, scan.pdf, "application/pdf");

  // Relu après les envois, qui peuvent être longs : on n'écrase pas une signature
  // arrivée entre-temps.
  const convention = await getStageConvention(params.conventionId);
  const sig = convention?.signatures.find((s) => s.id === params.signatureId);
  if (!convention || !sig) return { ok: false, error: "Signature introuvable." };
  const blocker = paperSubmissionBlocker(convention, sig);
  if (blocker) return { ok: false, error: blocker };
  if (sig.signToken !== initialSig.signToken) {
    return { ok: false, error: "La convention a changé pendant l'envoi. Utilisez le dernier e-mail reçu." };
  }

  const submission: StagePaperSubmission = {
    id,
    s3Key,
    originalS3Keys,
    emailS3Key,
    fileName: params.files[0]!.name.slice(0, 160) || "convention-signee.pdf",
    receivedAt: new Date().toISOString(),
    channel: params.channel,
    signerName: params.signerName?.trim().slice(0, 160) || undefined,
    fromEmail: params.fromEmail?.trim().slice(0, 200) || undefined,
    emailMessageId: params.emailMessageId,
    versionCode: sig.signToken ? stageReplyCode(sig.signToken) : "",
  };
  let next: StageConvention = {
    ...convention,
    signatures: convention.signatures.map((s) =>
      s.id === sig.id
        ? { ...s, paperSubmission: submission, signConfirmCode: undefined, signConfirmCodeSentAt: undefined }
        : s,
    ),
  };
  next = withHistory(
    next,
    submission.signerName || submission.fromEmail || sig.label,
    "DOCUMENT_SIGNE_RECU",
    `${sig.role} · ${params.channel === "email" ? `e-mail de ${submission.fromEmail || "?"}` : "page de signature"} · ${originalS3Keys.join(", ")}`,
  );
  await saveStageConvention(next);
  await notifyStagePaperToReview(next, sig, submission).catch((e) =>
    console.error("[stages] notify paper to review:", e),
  );
  return { ok: true, convention: next };
}

/** Validation ou refus, par l'établissement, du document reçu. */
export async function reviewPaperSubmission(params: {
  conventionId: string;
  signatureId: string;
  /** Identifie le document réellement vu : un nouvel envoi entre-temps annule la décision. */
  submissionId: string;
  approved: boolean;
  reason?: string;
  byName: string;
}): Promise<{ ok: true; convention: StageConvention; message: string } | { ok: false; error: string }> {
  const convention = await getStageConvention(params.conventionId);
  if (!convention) return { ok: false, error: "Convention introuvable." };
  const sig = convention.signatures.find((s) => s.id === params.signatureId);
  const submission = sig?.paperSubmission;
  if (!sig || !submission || submission.id !== params.submissionId) {
    return { ok: false, error: "Ce document n'est plus en attente (remplacé ou déjà traité). Actualisez la page." };
  }
  const blocker = paperSubmissionBlocker(convention, sig);
  if (blocker) return { ok: false, error: blocker };

  if (
    params.approved &&
    (!sig.signToken || stageReplyCode(sig.signToken) !== submission.versionCode)
  ) {
    return {
      ok: false,
      error: "La convention ou le signataire a changé depuis la réception : refusez ce document pour en redemander un.",
    };
  }

  const now = new Date().toISOString();
  const replaceSig = (next: StageSignature) =>
    convention.signatures.map((s) => (s.id === sig.id ? next : s));

  if (!params.approved) {
    const reason = params.reason?.trim().slice(0, 1000) || "";
    if (!reason) return { ok: false, error: "Indiquez le motif du refus." };
    const refused: StageSignature = { ...sig, paperSubmission: undefined };
    const next = withHistory(
      { ...convention, signatures: replaceSig(refused) },
      params.byName,
      "DOCUMENT_SIGNE_REFUSE",
      `${sig.role} · ${reason}`,
    );
    await saveStageConvention(next);
    const mail = await notifyStagePaperRefused(next, refused, reason).catch(() => ({ sent: false }));
    return {
      ok: true,
      convention: next,
      message: mail.sent
        ? "Document refusé. Le signataire a été invité à le renvoyer."
        : "Document refusé. Attention : l'e-mail au signataire n'est pas parti, relancez-le.",
    };
  }

  const signed: StageSignature = {
    ...sig,
    status: "signe",
    signedAt: submission.receivedAt,
    signedBy: submission.signerName || sig.label,
    signMethod: "paper_upload",
    paperUploadS3Key: submission.s3Key,
    paperUploadFileName: submission.fileName,
    paperAppended: true,
    paperSubmission: undefined,
    signaturePngS3Key: undefined,
    reviewStatus: "accepted",
    reviewNote: undefined,
    reviewedAt: now,
    reviewedBy: params.byName,
  };
  const signatures = replaceSig(signed);
  const allValidated = conventionAllSignaturesValidated(signatures);
  let next: StageConvention = withHistory(
    { ...convention, signatures, status: allValidated ? "signed" : "signatures_pending" },
    params.byName,
    "DOCUMENT_SIGNE_VALIDE",
    sig.role,
  );

  if (isScoliaGeneratedConventionPdf(next)) {
    // La génération ajoute elle-même les exemplaires validés à la suite.
    next = await generateAndStoreConventionPdf(next);
  } else if (next.uploadedPdf?.s3Key) {
    // Document déposé : on complète la case du signataire puis on ajoute les pages.
    const annotated = await annotateSignatureStatusOnConventionPdf({ convention: next, signature: signed });
    if (!annotated.ok) console.warn("[stages] annotate paper:", annotated.error);
    // Retire puis rajoute les exemplaires : un nouvel essai ne les double pas.
    await rewriteStoredPaperCopies(next);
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
  return {
    ok: true,
    convention: next,
    message: allValidated
      ? "Signature validée. La convention est complète."
      : "Signature validée. L'exemplaire signé est ajouté à la suite de la convention.",
  };
}
