/**
 * Référence portée par les e-mails de signature envoyés au tuteur / RH, pour rattacher
 * leur réponse (convention signée en pièce jointe) au bon établissement, dossier et
 * signataire. Elle est dérivée du jeton de signature : elle change dès que le jeton est
 * régénéré (convention corrigée), et ne permet pas de retrouver le jeton.
 */
import { createHash } from "crypto";

const ALPHABET = "abcdefghjkmnpqrstuvwxyz23456789";
const CODE_LENGTH = 12;
const CODE = `[${ALPHABET}]{${CODE_LENGTH}}`;

/** Pseudo-adresse sous laquelle la correspondance code → dossier est rangée. */
export const STAGE_REPLY_LOOKUP_KEY = "mailreply";

export type StageReplyRef = { slug: string; code: string };

export function stageReplyCode(signToken: string): string {
  const hash = createHash("sha256").update(`stage-reply:${signToken}`).digest();
  let out = "";
  for (let i = 0; i < CODE_LENGTH; i++) out += ALPHABET[hash[i]! % ALPHABET.length];
  return out;
}

function cleanSlug(slug: string): string {
  return slug.trim().toLowerCase().replace(/[^a-z0-9-]/g, "");
}

/** `boite+{slug}--stg-{code}@domaine`, ou null si l'adresse ne peut pas être construite. */
export function stageReplyAddress(mailbox: string, ref: StageReplyRef): string | null {
  const m = mailbox.trim().match(/^([^\s@<>+]+)(?:\+[^\s@<>]*)?@([^\s@<>]+\.[^\s@<>]+)$/);
  const slug = cleanSlug(ref.slug);
  if (!m || !slug) return null;
  const local = `${m[1]}+${slug}--stg-${ref.code}`;
  // Une partie locale d'adresse est limitée à 64 caractères.
  return local.length <= 64 ? `${local}@${m[2]}` : null;
}

export function stageReplySubjectTag(ref: StageReplyRef): string {
  return `[Réf. STG-${ref.code}-${cleanSlug(ref.slug)}]`;
}

export function stageReplyMessageId(ref: StageReplyRef, domain: string, nonce: string): string {
  return `<stg.${cleanSlug(ref.slug)}.${ref.code}.${nonce}@${domain}>`;
}

const ADDRESS_RE = new RegExp(`\\+([a-z0-9-]+?)--stg-(${CODE})@`, "i");
const SUBJECT_RE = new RegExp(`STG-(${CODE})-([a-z0-9-]+)`, "i");
const THREAD_RE = new RegExp(`stg\\.([a-z0-9-]+)\\.(${CODE})\\.`, "i");

/**
 * Cherche la référence, du plus fiable au moins fiable : adresse destinataire, objet,
 * fil de discussion, puis texte cité (transfert recopiant l'e-mail d'origine).
 */
export function findStageReplyRef(source: {
  addresses?: Array<string | null | undefined>;
  subject?: string | null;
  threadIds?: Array<string | null | undefined>;
  body?: string | null;
}): StageReplyRef | null {
  const make = (slug: string, code: string): StageReplyRef => ({
    slug: slug.toLowerCase(),
    code: code.toLowerCase(),
  });
  for (const value of source.addresses ?? []) {
    const m = value?.match(ADDRESS_RE);
    if (m) return make(m[1]!, m[2]!);
  }
  const subject = source.subject?.match(SUBJECT_RE);
  if (subject) return make(subject[2]!, subject[1]!);
  for (const value of source.threadIds ?? []) {
    const m = value?.match(THREAD_RE);
    if (m) return make(m[1]!, m[2]!);
  }
  const bodyAddress = source.body?.match(ADDRESS_RE);
  if (bodyAddress) return make(bodyAddress[1]!, bodyAddress[2]!);
  const bodyTag = source.body?.match(SUBJECT_RE);
  return bodyTag ? make(bodyTag[2]!, bodyTag[1]!) : null;
}
