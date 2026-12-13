import { PutObjectCommand } from "@aws-sdk/client-s3";
import { getTenantDataS3Client } from "@/app/lib/s3-clients";
import { getBucketName } from "@/app/lib/s3-storage";
import { buildStageConventionPdf, conventionPdfFilename } from "@/app/lib/stage-pdf";
import { saveStageConvention } from "@/app/lib/stage-storage";
import {
  STAGE_S3,
  STAGE_SIGNER_ROLE_LABELS,
  type StageConvention,
  type StageSignature,
} from "@/app/lib/stage-types";
import { appendPaperCopies, removePaperCopies } from "@/app/lib/stage-paper-scan";

export function paperCopyTitle(sig: StageSignature): string {
  const date = sig.signedAt ? new Date(sig.signedAt).toLocaleDateString("fr-FR") : "";
  return `Exemplaire signé sur papier — ${STAGE_SIGNER_ROLE_LABELS[sig.role]}${date ? ` — reçu le ${date}` : ""}`;
}

/** Ajoute à la suite du PDF les exemplaires papier validés (un même fichier une seule fois). */
export async function withAppendedPaperCopies(
  convention: StageConvention,
  pdf: Uint8Array,
): Promise<Uint8Array> {
  const signed = convention.signatures.filter(
    (s) => s.status === "signe" && s.paperAppended && s.paperUploadS3Key,
  );
  if (!signed.length) return pdf;
  const { GetObjectCommand } = await import("@aws-sdk/client-s3");
  const s3 = await getTenantDataS3Client();
  const copies = [];
  for (const sig of signed) {
    const obj = await s3.send(
      new GetObjectCommand({ Bucket: await getBucketName(), Key: sig.paperUploadS3Key! }),
    );
    const bytes = await obj.Body?.transformToByteArray();
    // Ne jamais produire en silence une convention sans la preuve annoncée dans la case.
    if (!bytes?.length) throw new Error(`Exemplaire signé introuvable : ${sig.paperUploadS3Key}`);
    copies.push({ pdf: bytes, title: paperCopyTitle(sig) });
  }
  return appendPaperCopies(pdf, copies);
}

/** PDF papier adopté comme original (ne plus régénérer le PDF ScolIA). */
export function isPaperBasedConventionPdf(convention: StageConvention): boolean {
  return convention.uploadedPdf?.source === "paper_signed";
}

/**
 * PDF généré par ScolIA après validation admin (préconvention en ligne).
 * Faux dès qu'un scan papier a remplacé le document principal.
 */
export function isScoliaGeneratedConventionPdf(convention: StageConvention): boolean {
  if (isPaperBasedConventionPdf(convention)) return false;
  if (convention.uploadedPdf?.source === "external_upload") return false;
  return convention.history.some((h) => h.action === "ADMIN_VALIDE");
}

async function buildAndPutConventionPdf(
  convention: StageConvention,
): Promise<{ convention: StageConvention; bytes: Uint8Array; fileName: string }> {
  const pdfBytes = await withAppendedPaperCopies(
    convention,
    await buildStageConventionPdf(convention),
  );
  const fileName = conventionPdfFilename(convention);
  const safeName = fileName.replace(/[^a-zA-Z0-9._-]/g, "_");
  const s3Key = convention.uploadedPdf?.s3Key ?? STAGE_S3.conventionUpload(convention.id, safeName);

  const s3Client = await getTenantDataS3Client();
  await s3Client.send(
    new PutObjectCommand({
      Bucket: await getBucketName(),
      Key: s3Key,
      Body: pdfBytes,
      ContentType: "application/pdf",
    }),
  );

  return {
    bytes: pdfBytes,
    fileName,
    convention: {
      ...convention,
      uploadedPdf: {
        s3Key,
        fileName,
        uploadedAt: new Date().toISOString(),
        source: "scolia_generated",
      },
    },
  };
}

/** Réécrit, à la suite du PDF stocké, les seuls exemplaires papier encore validés. */
export async function rewriteStoredPaperCopies(convention: StageConvention): Promise<void> {
  const key = convention.uploadedPdf?.s3Key;
  if (!key) return;
  const { GetObjectCommand } = await import("@aws-sdk/client-s3");
  const s3 = await getTenantDataS3Client();
  const bucket = await getBucketName();
  const obj = await s3.send(new GetObjectCommand({ Bucket: bucket, Key: key }));
  const bytes = await obj.Body?.transformToByteArray();
  if (!bytes?.length) return;
  const base = await removePaperCopies(bytes);
  const merged = await withAppendedPaperCopies(convention, base);
  if (merged === bytes) return;
  await s3.send(
    new PutObjectCommand({ Bucket: bucket, Key: key, Body: merged, ContentType: "application/pdf" }),
  );
}

/** Génère le PDF convention et le stocke dans S3 (préconvention en ligne). */
export async function generateAndStoreConventionPdf(
  convention: StageConvention,
): Promise<StageConvention> {
  const { convention: next } = await buildAndPutConventionPdf(convention);
  return next;
}

/** Même document que le téléchargement, sans rien écrire (consultation par une famille). */
export async function readConventionPdf(
  convention: StageConvention,
): Promise<{ bytes: Uint8Array; fileName: string }> {
  if (isScoliaGeneratedConventionPdf(convention)) {
    return {
      bytes: await withAppendedPaperCopies(convention, await buildStageConventionPdf(convention)),
      fileName: conventionPdfFilename(convention),
    };
  }
  // Document papier ou déposé : le téléchargement ne fait déjà que lire.
  return buildFreshConventionPdfDownload(convention);
}

/**
 * Téléchargement :
 * - PDF ScolIA (préconvention) : régénéré depuis les données + maj S3
 * - PDF papier / dépôt externe : sert le fichier S3 (signatures apposées dessus)
 */
export async function buildFreshConventionPdfDownload(
  convention: StageConvention,
): Promise<{ bytes: Uint8Array; fileName: string; convention: StageConvention }> {
  if (isScoliaGeneratedConventionPdf(convention)) {
    const result = await buildAndPutConventionPdf(convention);
    // Ne réécrit la convention que si son PDF change de place : sinon un simple
    // téléchargement pourrait écraser une signature arrivée entre-temps.
    if (
      convention.uploadedPdf?.s3Key !== result.convention.uploadedPdf?.s3Key ||
      convention.uploadedPdf?.source !== "scolia_generated"
    ) {
      await saveStageConvention(result.convention);
    }
    return result;
  }

  if (convention.uploadedPdf?.s3Key) {
    const { GetObjectCommand } = await import("@aws-sdk/client-s3");
    const { getTenantDataS3Client } = await import("@/app/lib/s3-clients");
    const { getBucketName } = await import("@/app/lib/s3-storage");
    const s3 = await getTenantDataS3Client();
    const obj = await s3.send(
      new GetObjectCommand({
        Bucket: await getBucketName(),
        Key: convention.uploadedPdf.s3Key,
      }),
    );
    const bytes = await obj.Body?.transformToByteArray();
    if (bytes?.length) {
      return {
        bytes,
        fileName: convention.uploadedPdf.fileName || conventionPdfFilename(convention),
        convention,
      };
    }
  }

  const bytes = await buildStageConventionPdf(convention);
  return {
    bytes,
    fileName: conventionPdfFilename(convention),
    convention,
  };
}
