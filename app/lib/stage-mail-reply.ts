/**
 * E-mail de signature du tuteur / RH : convention vierge en pièce jointe et adresse de
 * réponse qui rattache le document signé au bon dossier.
 */
import { GetObjectCommand } from "@aws-sdk/client-s3";
import { getTenantDataS3Client } from "@/app/lib/s3-clients";
import { getBucketName } from "@/app/lib/s3-storage";
import { getTenant } from "@/app/lib/tenant-context";
import { getPlatformImapConfig, platformMailerAddress } from "@/app/lib/tenant-mail";
import { buildStageConventionPdf, conventionPdfFilename } from "@/app/lib/stage-pdf";
import { removePaperCopies, stampVersionReference } from "@/app/lib/stage-paper-scan";
import { saveSignCodeLookup } from "@/app/lib/stage-storage";
import {
  STAGE_REPLY_LOOKUP_KEY,
  stageReplyAddress,
  stageReplyCode,
  stageReplyMessageId,
  stageReplySubjectTag,
} from "@/app/lib/stage-reply-ref";
import type { StageConvention, StageSignature } from "@/app/lib/stage-types";

export type StageSignMailReply = {
  replyTo: string;
  subjectTag: string;
  messageId: string;
  instructions: string[];
  attachments: Array<{ filename: string; content: Buffer; contentType: string }>;
};

/** Convention sans aucune signature (ou le document déposé, s'il n'est pas généré par ScolIA). */
async function blankConventionPdf(convention: StageConvention): Promise<Uint8Array> {
  const generatedByScolia = convention.history.some((h) => h.action === "ADMIN_VALIDE");
  if (!generatedByScolia && convention.uploadedPdf?.s3Key) {
    const s3 = await getTenantDataS3Client();
    const obj = await s3.send(
      new GetObjectCommand({ Bucket: await getBucketName(), Key: convention.uploadedPdf.s3Key }),
    );
    const bytes = await obj.Body?.transformToByteArray();
    if (!bytes?.length) throw new Error("PDF déposé introuvable.");
    return removePaperCopies(bytes);
  }
  return buildStageConventionPdf({
    ...convention,
    signatures: convention.signatures.map((s) => ({
      id: s.id,
      role: s.role,
      label: s.label,
      status: "en_attente",
      signEmail: s.signEmail,
    })),
  });
}

/**
 * Null pour les autres signataires, ou si la réponse par e-mail n'est pas possible :
 * l'e-mail part alors comme avant, avec le seul lien de signature.
 */
export async function prepareStageSignMailReply(
  convention: StageConvention,
  signature: StageSignature,
): Promise<StageSignMailReply | null> {
  if (signature.role !== "tuteur_entreprise" && signature.role !== "rh_entreprise") return null;
  if (!signature.signToken) return null;
  try {
    const mailbox = platformMailerAddress();
    if (!mailbox || !getPlatformImapConfig()) return null;
    const ref = { slug: (await getTenant()).slug, code: stageReplyCode(signature.signToken) };
    const replyTo = stageReplyAddress(mailbox, ref);
    if (!replyTo) return null;
    const subjectTag = stageReplySubjectTag(ref);
    const pdf = await stampVersionReference(
      await blankConventionPdf(convention),
      `Réf. STG-${ref.code}`,
    );
    await saveSignCodeLookup(STAGE_REPLY_LOOKUP_KEY, ref.code, {
      token: "",
      conventionId: convention.id,
      signatureId: signature.id,
      createdAt: new Date().toISOString(),
    });
    return {
      replyTo,
      subjectTag,
      messageId: stageReplyMessageId(ref, replyTo.split("@")[1]!, Date.now().toString(36)),
      instructions: [
        "Vous préférez signer sur papier ? La convention est jointe à cet e-mail :",
        "1. imprimez-la et signez-la (le cachet de l'entreprise est facultatif) ;",
        "2. répondez à CET e-mail en joignant le document signé complet (PDF, ou photos JPG / PNG de chaque page) ;",
        "3. ne modifiez pas l'objet de l'e-mail.",
        "",
        "La réponse doit être envoyée à cette adresse précise :",
        replyTo,
        "Si vous transférez cet e-mail à un collègue, il doit envoyer le document à cette adresse",
        `en gardant la mention ${subjectTag} dans l'objet.`,
        "L'établissement vérifie le document avant que la signature soit prise en compte.",
      ],
      attachments: [
        {
          filename: conventionPdfFilename(convention),
          content: Buffer.from(pdf),
          contentType: "application/pdf",
        },
      ],
    };
  } catch (err) {
    console.error("[stages] réponse par e-mail indisponible:", err);
    return null;
  }
}
