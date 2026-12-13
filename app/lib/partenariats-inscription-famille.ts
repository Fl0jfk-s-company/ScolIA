import "server-only";

/**
 * Partenariats — inscription en ligne par une famille de l’établissement.
 * Seuls les enfants liés à l’e-mail vérifié par code peuvent être inscrits.
 */
import { randomBytes } from "node:crypto";
import { and, count, eq, inArray } from "drizzle-orm";
import { getDb } from "@/db/index";
import { partenariatInscription, partenariatOffre } from "@/db/schema";
import type { PartenariatInscriptionDocument } from "@/db/schema-partenariats";
import { deleteObject, putObject } from "@/app/lib/s3-storage";
import { mapInscription, savePartenariatSignature } from "@/app/lib/partenariats-db";
import { listFamilleForSession, type FamilleSession } from "@/app/lib/partenariats-famille-acces";
import {
  PARTENARIAT_DOC_MAX_BYTES,
  PARTENARIAT_DOC_TYPES,
  isInscriptionWindowOpen,
  validateAnswers,
  type PartenariatInscriptionRecord,
  type PartenariatOffreRecord,
} from "@/app/lib/partenariats-types";

export type FamilleInscriptionFile = {
  docId: string;
  fileName: string;
  contentType: string;
  buffer: Buffer;
};

export type FamilleInscriptionInput = {
  eleveIds: string[];
  parentFirstName: string;
  parentLastName: string;
  parentPhone: string;
  answers: Record<string, string>;
  files: FamilleInscriptionFile[];
  engagementAccepted: boolean;
  signatureDataUrl: string | null;
};

/** Erreur montrée telle quelle à la famille. */
export class InscriptionFamilleError extends Error {}

/** Le contenu correspond-il vraiment au type annoncé (PDF, JPEG, PNG, WebP, HEIC) ? */
function contentMatchesType(buf: Buffer, type: string): boolean {
  const head = buf.subarray(0, 12);
  switch (type) {
    case "application/pdf":
      return head.subarray(0, 4).toString("latin1") === "%PDF";
    case "image/jpeg":
      return head[0] === 0xff && head[1] === 0xd8;
    case "image/png":
      return head.subarray(0, 4).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47]));
    case "image/webp":
      return head.subarray(0, 4).toString("latin1") === "RIFF" && head.subarray(8, 12).toString("latin1") === "WEBP";
    case "image/heic":
      return (
        head.subarray(4, 8).toString("latin1") === "ftyp" &&
        ["heic", "heix", "hevc", "mif1", "msf1"].includes(head.subarray(8, 12).toString("latin1"))
      );
    default:
      return false;
  }
}

function fail(msg: string): never {
  throw new InscriptionFamilleError(msg);
}

export async function submitFamilleInscriptions(
  session: FamilleSession,
  offre: PartenariatOffreRecord,
  input: FamilleInscriptionInput,
): Promise<PartenariatInscriptionRecord[]> {
  if (!offre.enabled || offre.kind !== "inscription") fail("Cette offre n’accepte pas d’inscription en ligne.");
  if (!isInscriptionWindowOpen(offre)) fail("Les inscriptions sont fermées pour cette offre.");

  const eleveIds = [...new Set(input.eleveIds)];
  if (eleveIds.length === 0) fail("Choisissez au moins un enfant.");

  const famille = await listFamilleForSession(session, offre);
  const byId = new Map(famille.enfants.map((e) => [e.id, e]));
  for (const id of eleveIds) {
    const enfant = byId.get(id);
    if (!enfant) fail("Cet enfant n’est pas rattaché à votre adresse e-mail.");
    if (!enfant.eligible) fail(`${enfant.prenom} ${enfant.nom} : ${enfant.raison}.`);
  }

  const parentFirstName = input.parentFirstName.trim().slice(0, 80);
  const parentLastName = input.parentLastName.trim().slice(0, 80);
  if (!parentFirstName || !parentLastName) fail("Indiquez votre prénom et votre nom.");

  const answers: Record<string, string> = {};
  for (const q of offre.formQuestions) {
    const v = String(input.answers[q.id] ?? "").trim().slice(0, 2000);
    if (v) answers[q.id] = v;
  }
  const answerError = validateAnswers(offre.formQuestions, answers);
  if (answerError) fail(answerError);

  const filesByDoc = new Map<string, FamilleInscriptionFile>();
  for (const f of input.files) {
    if (!offre.formDocuments.some((d) => d.id === f.docId)) continue;
    if (!PARTENARIAT_DOC_TYPES[f.contentType]) fail(`« ${f.fileName} » : seuls les PDF et les photos sont acceptés.`);
    if (f.buffer.length === 0) fail(`« ${f.fileName} » est vide.`);
    if (f.buffer.length > PARTENARIAT_DOC_MAX_BYTES) fail(`« ${f.fileName} » dépasse 10 Mo.`);
    if (!contentMatchesType(f.buffer, f.contentType)) fail(`« ${f.fileName} » n’est pas un PDF ou une photo valide.`);
    filesByDoc.set(f.docId, f);
  }
  for (const d of offre.formDocuments) {
    if (d.required && !filesByDoc.has(d.id)) fail(`Document manquant : « ${d.label} ».`);
  }

  if (!input.engagementAccepted) fail("Vous devez accepter l’engagement.");
  if (offre.requireSignature && !input.signatureDataUrl?.trim()) fail("La signature est obligatoire.");
  if (input.signatureDataUrl?.trim()) {
    const m = /^data:image\/(png|jpeg|jpg);base64,([A-Za-z0-9+/=]+)$/i.exec(input.signatureDataUrl.trim());
    if (!m || Buffer.byteLength(m[2], "base64") > 2 * 1024 * 1024) fail("Signature invalide : recommencez-la.");
  }

  const db = getDb();
  const now = new Date();
  const rows = await db.transaction(async (tx) => {
    // Verrou sur l'offre : deux envois simultanés ne peuvent pas prendre la même place.
    const [locked] = await tx
      .select({ maxPlaces: partenariatOffre.maxPlaces })
      .from(partenariatOffre)
      .where(eq(partenariatOffre.id, offre.id))
      .for("update");
    if (!locked) fail("Offre introuvable.");
    const [taken] = await tx
      .select({ n: count() })
      .from(partenariatInscription)
      .where(
        and(
          eq(partenariatInscription.offreId, offre.id),
          inArray(partenariatInscription.status, ["soumise", "validee"]),
          inArray(partenariatInscription.eleveId, eleveIds),
        ),
      );
    if (Number(taken?.n || 0) > 0) fail("Un de ces enfants est déjà inscrit.");
    if (locked.maxPlaces != null) {
      const [all] = await tx
        .select({ n: count() })
        .from(partenariatInscription)
        .where(
          and(
            eq(partenariatInscription.offreId, offre.id),
            inArray(partenariatInscription.status, ["soumise", "validee"]),
          ),
        );
      if (Number(all?.n || 0) + eleveIds.length > locked.maxPlaces) {
        fail("Il n’y a plus assez de places disponibles pour cette offre.");
      }
    }
    return tx
      .insert(partenariatInscription)
      .values(
        eleveIds.map((id) => {
          const e = byId.get(id)!;
          return {
            etablissementId: session.etabId,
            offreId: offre.id,
            eleveId: id,
            eleveFirstName: e.prenom.slice(0, 80),
            eleveLastName: e.nom.slice(0, 80),
            eleveNiveau: (e.niveauLabel || "").slice(0, 40),
            eleveClasse: e.classe.slice(0, 40),
            parentFirstName,
            parentLastName,
            parentEmail: session.email,
            parentPhone: input.parentPhone.trim().slice(0, 40),
            answers,
            engagementAcceptedAt: now,
            emailVerifiedAt: session.verifiedAt,
            status: "soumise",
            updatedAt: now,
          };
        }),
      )
      .returning();
  });

  const uploaded: string[] = [];
  try {
    const documents: PartenariatInscriptionDocument[] = [];
    for (const d of offre.formDocuments) {
      const f = filesByDoc.get(d.id);
      if (!f) continue;
      const ext = PARTENARIAT_DOC_TYPES[f.contentType];
      const key = `partenariats/documents/${offre.id}/${session.accesId}/${d.id}-${randomBytes(6).toString("hex")}.${ext}`;
      await putObject(key, f.buffer, f.contentType);
      uploaded.push(key);
      documents.push({
        docId: d.id,
        label: d.label,
        fileName: f.fileName.slice(0, 160),
        contentType: f.contentType,
        size: f.buffer.length,
        s3Key: key,
      });
    }
    const out: PartenariatInscriptionRecord[] = [];
    for (const row of rows) {
      let signatureS3Key: string | null = null;
      if (input.signatureDataUrl?.trim()) {
        signatureS3Key = await savePartenariatSignature(offre.id, row.id, input.signatureDataUrl);
        uploaded.push(signatureS3Key);
      }
      const [updated] = await db
        .update(partenariatInscription)
        .set({ signatureS3Key, documents, updatedAt: new Date() })
        .where(eq(partenariatInscription.id, row.id))
        .returning();
      out.push(mapInscription(updated));
    }
    return out;
  } catch (e) {
    // Envoi non abouti : on efface tout, pour ne pas laisser un dossier incomplet.
    await db.delete(partenariatInscription).where(
      inArray(
        partenariatInscription.id,
        rows.map((r) => r.id),
      ),
    );
    await Promise.all(uploaded.map((k) => deleteObject(k).catch(() => undefined)));
    throw e;
  }
}
