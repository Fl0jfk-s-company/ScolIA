/**
 * Réponses aux e-mails de signature relevées dans la boîte plateforme : la pièce jointe
 * est mise en attente de vérification. Rien n'est jamais signé automatiquement.
 */
import type { ParsedMail, Attachment } from "mailparser";
import { runWithTenant } from "@/app/lib/tenant-context";
import { resolveTenantBySlug } from "@/app/lib/tenant-registry";
import { platformMailerAddress } from "@/app/lib/tenant-mail";
import { getSignCodeLookup, getStageConvention } from "@/app/lib/stage-storage";
import { paperSubmissionBlocker, submitPaperSignature } from "@/app/lib/stage-paper-submission";
import { PAPER_MAX_INPUT_BYTES, paperKind } from "@/app/lib/stage-paper-scan";
import { forwardStageReplyToSchool, notifyStageReplyOutcome } from "@/app/lib/stage-notify";
import {
  STAGE_REPLY_LOOKUP_KEY,
  findStageReplyRef,
  stageReplyCode,
  type StageReplyRef,
} from "@/app/lib/stage-reply-ref";
import { selectSignedDocumentAttachments } from "@/app/lib/stage-reply-attachments";

function addressTexts(parsed: ParsedMail): string[] {
  const out: string[] = [];
  for (const field of [parsed.to, parsed.cc]) {
    for (const item of Array.isArray(field) ? field : field ? [field] : []) out.push(item.text);
  }
  for (const name of ["delivered-to", "x-original-to", "envelope-to"]) {
    const value = parsed.headers.get(name);
    if (typeof value === "string") out.push(value);
    else if (value && typeof value === "object" && "text" in value) {
      out.push(String((value as { text: unknown }).text));
    }
  }
  return out;
}

export function stageReplyRefFromMail(parsed: ParsedMail): StageReplyRef | null {
  // Nos propres envois qui reviendraient dans la boîte ne sont pas des réponses.
  const from = parsed.from?.value[0]?.address?.toLowerCase();
  if (from && from === platformMailerAddress()?.toLowerCase()) return null;
  const references = Array.isArray(parsed.references)
    ? parsed.references
    : parsed.references
      ? [parsed.references]
      : [];
  return findStageReplyRef({
    addresses: addressTexts(parsed),
    subject: parsed.subject,
    threadIds: [parsed.inReplyTo, ...references],
    body: parsed.text,
  });
}

/** Réponses automatiques (absence…) : transmises, mais on ne leur répond jamais. */
function isAutomaticMail(parsed: ParsedMail): boolean {
  const auto = String(parsed.headers.get("auto-submitted") ?? "").toLowerCase();
  if (auto && auto !== "no") return true;
  return /^(bulk|junk|auto_reply)$/i.test(String(parsed.headers.get("precedence") ?? ""));
}

/**
 * Traite une réponse rattachée à une convention.
 * `done` : l'e-mail peut être marqué lu. Une erreur le laisse à relever plus tard.
 * `unknown` : référence introuvable, à laisser aux autres traitements.
 */
export async function ingestStageReplyMail(
  ref: StageReplyRef,
  parsed: ParsedMail,
  rawEmail: Buffer,
): Promise<"done" | "unknown"> {
  const tenant = await resolveTenantBySlug(ref.slug);
  if (!tenant) return "unknown";

  return runWithTenant(tenant, async () => {
    const lookup = await getSignCodeLookup(STAGE_REPLY_LOOKUP_KEY, ref.code);
    const convention = lookup ? await getStageConvention(lookup.conventionId) : null;
    if (!lookup || !convention) return "unknown" as const;

    const fromEmail = parsed.from?.value[0]?.address?.trim() || "";
    const subject = parsed.subject || "";
    const body = (parsed.text || "").trim();
    const automatic = isAutomaticMail(parsed);
    const forward = (reason: string) =>
      forwardStageReplyToSchool({ convention, reason, fromEmail, subject, body, rawEmail });
    const answer = async (title: string, lines: string[]) => {
      if (automatic) return;
      await notifyStageReplyOutcome({ convention, to: fromEmail, subject: title, lines }).catch((e) =>
        console.error("[stages] réponse au signataire:", e),
      );
    };

    const signature = convention.signatures.find((s) => s.id === lookup.signatureId);
    const messageId = parsed.messageId?.trim() || undefined;
    // Déjà enregistré (relève précédente interrompue avant le marquage « lu »).
    if (messageId && signature?.paperSubmission?.emailMessageId === messageId) return "done" as const;

    if (!signature?.signToken || stageReplyCode(signature.signToken) !== ref.code) {
      await forward(
        "Réponse à un ancien e-mail de signature (convention modifiée ou signataire changé depuis). Le document joint n'a pas été pris en compte.",
      );
      await answer("Merci d'utiliser le dernier e-mail reçu", [
        "Votre réponse porte sur une ancienne version de la convention : elle n'a pas été prise en compte.",
        "Merci de répondre au dernier e-mail de demande de signature, avec la convention qui y est jointe.",
        "Si vous ne l'avez pas reçu, contactez l'établissement.",
      ]);
      return "done" as const;
    }

    const files: Attachment[] = selectSignedDocumentAttachments(parsed.attachments || []);
    if (automatic || !files.length) {
      await forward(
        "Réponse sans document signé exploitable (question, message automatique ou format autre que PDF, JPG ou PNG).",
      );
      // Pièce reçue mais illisible (photo HEIC, Word, image trop petite…) : on le dit.
      if (parsed.attachments?.some((a) => !a.related)) {
        await answer("Pièce jointe non lue", [
          "Nous n'avons pas pu lire votre pièce jointe. Merci de renvoyer la convention signée en PDF, ou en photos JPG / PNG nettes de chaque page.",
        ]);
      }
      return "done" as const;
    }

    const blocker = paperSubmissionBlocker(convention, signature);
    if (blocker) {
      await forward(`Document reçu mais non pris en compte. ${blocker}`);
      await answer("Document non pris en compte", [blocker]);
      return "done" as const;
    }
    if (files.reduce((sum, f) => sum + f.content.length, 0) > PAPER_MAX_INPUT_BYTES) {
      await forward("Document reçu mais trop lourd (25 Mo maximum).");
      await answer("Document trop lourd", ["Merci de renvoyer un document de moins de 25 Mo."]);
      return "done" as const;
    }

    const result = await submitPaperSignature({
      conventionId: convention.id,
      signatureId: signature.id,
      files: files.map((f, i) => ({
        name: f.filename || `document-${i + 1}.${paperKind(f.content) || "pdf"}`,
        bytes: f.content,
      })),
      channel: "email",
      fromEmail,
      rawEmail,
      emailMessageId: messageId,
    });
    if (!result.ok) {
      await forward(`Document reçu mais non pris en compte. ${result.error}`);
      await answer("Document non pris en compte", [result.error]);
      return "done" as const;
    }
    await answer("Document bien reçu", [
      "Nous avons bien reçu votre document. L'établissement va le vérifier avant de prendre la signature en compte.",
    ]);
    return "done" as const;
  });
}
