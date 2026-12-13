import { paperKind } from "@/app/lib/stage-paper-scan";

/** En dessous, une image est un logo de signature d'e-mail, pas une page photographiée. */
const MIN_PHOTO_BYTES = 80 * 1024;

type MailAttachment = { content: Buffer; related?: boolean };

/**
 * Pièces jointes pouvant être la convention signée : les PDF et les photos assez grandes
 * (certains téléphones les insèrent dans le corps du message). En cas de mélange, tout est
 * présenté à la vérification plutôt que d'écarter en silence une page signée.
 * Le type est lu dans le fichier, pas dans son nom.
 */
export function selectSignedDocumentAttachments<T extends MailAttachment>(attachments: T[]): T[] {
  return attachments.filter((a) => {
    const kind = paperKind(a.content);
    return kind === "pdf" || (kind !== null && a.content.length >= MIN_PHOTO_BYTES);
  });
}
