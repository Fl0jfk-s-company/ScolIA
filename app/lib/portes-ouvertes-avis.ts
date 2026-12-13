import "server-only";

import { createHash, randomBytes } from "node:crypto";
import { and, eq, inArray, isNull, lt, or } from "drizzle-orm";
import { getDb } from "@/db/index";
import { portesOuvertesAvis } from "@/db/schema";
import { loadAppConfig } from "@/app/lib/app-config";
import { escapeHtml } from "@/app/lib/escape-html";
import { resolveCurrentEtablissementId } from "@/app/lib/ent-core-db";
import { getPortesOuvertesArchive } from "@/app/lib/portes-ouvertes-archive";
import { getPortesOuvertesConfig } from "@/app/lib/portes-ouvertes-db";
import { sendPortesOuvertesMail } from "@/app/lib/portes-ouvertes-mail";

/**
 * Mail de suivi des portes ouvertes, envoyé À LA MAIN depuis une session archivée.
 * - « venus » / « tous » : mail « Comment s'est passée votre visite ? » avec une note de 0 à 10 ;
 * - « absents » : mail « Vous n'avez pas pu venir ? », sans note.
 * Une famille (e-mail) ne reçoit jamais deux fois le mail pour une même archive.
 */

export type AvisAudience = "venus" | "tous" | "absents";

/** Lien valable 120 jours après l'envoi. */
const TOKEN_TTL_MS = 120 * 24 * 60 * 60 * 1000;
/** Un envoi « en cours » bloqué (crash) est repris après 15 min. */
const SENDING_STALE_MS = 15 * 60 * 1000;
const DEFAULT_ACCENT = "#5b21b6";

type ArchRow = Record<string, unknown>;

export type ArchiveFamily = {
  registrationId: string;
  email: string;
  firstName: string;
  lastName: string;
  childLabel: string;
  cycle: string;
  visited: boolean;
};

const str = (v: unknown) => (typeof v === "string" ? v.trim() : "");

function hashToken(token: string): string {
  return createHash("sha256").update(token).digest("hex");
}

async function requireEtabId(): Promise<string> {
  const id = await resolveCurrentEtablissementId();
  if (!id) throw new Error("Établissement introuvable (tenant).");
  return id;
}

/** Familles d'une archive, regroupées par e-mail (une famille venue avec deux enfants = un seul mail). */
export function familiesFromArchive(registrations: ArchRow[]): ArchiveFamily[] {
  const byEmail = new Map<string, ArchiveFamily>();
  for (const r of registrations) {
    const email = str(r.email).toLowerCase();
    if (!email || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) continue;
    const child = [str(r.childFirstName), str(r.childLastName)].filter(Boolean).join(" ");
    const visited = Boolean(r.visitedAt);
    const prev = byEmail.get(email);
    if (prev) {
      if (child && !prev.childLabel.split(", ").includes(child)) {
        prev.childLabel = prev.childLabel ? `${prev.childLabel}, ${child}` : child;
      }
      prev.visited = prev.visited || visited;
      continue;
    }
    byEmail.set(email, {
      registrationId: str(r.id),
      email,
      firstName: str(r.firstName),
      lastName: str(r.lastName),
      childLabel: child,
      cycle: str(r.cycle),
      visited,
    });
  }
  return [...byEmail.values()];
}

function matchesAudience(f: { visited: boolean }, audience: AvisAudience): boolean {
  if (audience === "venus") return f.visited;
  if (audience === "absents") return !f.visited;
  return true;
}

export type AvisAnswer = {
  firstName: string;
  lastName: string;
  childLabel: string | null;
  cycle: string | null;
  score: number;
  comment: string | null;
  answeredAt: string;
};

export type AvisOverview = {
  archiveId: string;
  title: string;
  families: { venus: number; absents: number; tous: number };
  /** Familles pas encore contactées, par public. */
  toSend: { venus: number; absents: number; tous: number };
  sent: number;
  answers: AvisAnswer[];
  average: number | null;
  preinscriptionUrl: string | null;
};

export async function getAvisOverview(archiveId: string): Promise<AvisOverview | null> {
  const etabId = await requireEtabId();
  const archive = await getPortesOuvertesArchive(archiveId);
  if (!archive) return null;
  const families = familiesFromArchive(archive.registrations);
  const rows = await getDb()
    .select()
    .from(portesOuvertesAvis)
    .where(and(eq(portesOuvertesAvis.etablissementId, etabId), eq(portesOuvertesAvis.archiveId, archiveId)));
  const sentEmails = new Set(rows.filter((r) => r.sentAt).map((r) => r.email));
  const pending = families.filter((f) => !sentEmails.has(f.email));
  const answers: AvisAnswer[] = rows
    .filter((r) => r.score !== null && r.answeredAt)
    .map((r) => ({
      firstName: r.firstName,
      lastName: r.lastName,
      childLabel: r.childLabel,
      cycle: r.cycle,
      score: r.score as number,
      comment: r.comment,
      answeredAt: (r.answeredAt as Date).toISOString(),
    }))
    .sort((a, b) => b.answeredAt.localeCompare(a.answeredAt));
  const average = answers.length
    ? Math.round((answers.reduce((s, a) => s + a.score, 0) / answers.length) * 10) / 10
    : null;
  const config = await getPortesOuvertesConfig(etabId);
  return {
    archiveId,
    title: archive.title,
    families: {
      venus: families.filter((f) => f.visited).length,
      absents: families.filter((f) => !f.visited).length,
      tous: families.length,
    },
    toSend: {
      venus: pending.filter((f) => f.visited).length,
      absents: pending.filter((f) => !f.visited).length,
      tous: pending.length,
    },
    sent: sentEmails.size,
    answers,
    average,
    preinscriptionUrl: config.preinscriptionUrl?.trim() || null,
  };
}

/** Réponses d'une archive (export Excel). */
export async function listAvisRows(archiveId: string) {
  const etabId = await requireEtabId();
  return getDb()
    .select()
    .from(portesOuvertesAvis)
    .where(and(eq(portesOuvertesAvis.etablissementId, etabId), eq(portesOuvertesAvis.archiveId, archiveId)));
}

export type ClaimedAvis = {
  id: string;
  email: string;
  firstName: string;
  lastName: string;
};

/**
 * Réserve les familles à contacter (jamais deux fois) : crée les lignes manquantes puis « verrouille »
 * celles qui ne sont ni envoyées ni en cours d'envoi. Retourne ce qu'il faut envoyer.
 */
export async function claimAvisRecipients(params: {
  archiveId: string;
  audience: AvisAudience;
}): Promise<{ ok: true; etabId: string; title: string; claimed: ClaimedAvis[] } | { ok: false; status: number; error: string }> {
  const etabId = await requireEtabId();
  const archive = await getPortesOuvertesArchive(params.archiveId);
  if (!archive) return { ok: false, status: 404, error: "Archive introuvable." };
  const targets = familiesFromArchive(archive.registrations).filter((f) => matchesAudience(f, params.audience));
  if (targets.length === 0) return { ok: true, etabId, title: archive.title, claimed: [] };

  const db = getDb();
  await db
    .insert(portesOuvertesAvis)
    .values(
      targets.map((f) => ({
        etablissementId: etabId,
        archiveId: params.archiveId,
        registrationId: f.registrationId,
        email: f.email,
        firstName: f.firstName,
        lastName: f.lastName,
        childLabel: f.childLabel || null,
        cycle: f.cycle || null,
        visited: f.visited,
      })),
    )
    .onConflictDoNothing();

  const now = new Date();
  const claimed = await db
    .update(portesOuvertesAvis)
    .set({ sendingAt: now })
    .where(
      and(
        eq(portesOuvertesAvis.etablissementId, etabId),
        eq(portesOuvertesAvis.archiveId, params.archiveId),
        inArray(
          portesOuvertesAvis.email,
          targets.map((f) => f.email),
        ),
        isNull(portesOuvertesAvis.sentAt),
        or(
          isNull(portesOuvertesAvis.sendingAt),
          lt(portesOuvertesAvis.sendingAt, new Date(now.getTime() - SENDING_STALE_MS)),
        ),
      ),
    )
    .returning({
      id: portesOuvertesAvis.id,
      email: portesOuvertesAvis.email,
      firstName: portesOuvertesAvis.firstName,
      lastName: portesOuvertesAvis.lastName,
    });
  return { ok: true, etabId, title: archive.title, claimed };
}

type MailBranding = {
  schoolName: string;
  accent: string;
  logoUrl: string | null;
  contactPhone: string | null;
  preinscriptionUrl: string | null;
};

export async function loadAvisBranding(baseUrl: string, etabId?: string): Promise<MailBranding> {
  const bundle = await loadAppConfig();
  const id = bundle.identity;
  const config = await getPortesOuvertesConfig(etabId);
  const accent = /^#[0-9a-f]{6}$/i.test(id.dashboardAccent ?? "") ? (id.dashboardAccent as string) : DEFAULT_ACCENT;
  const rawLogo = id.headerLogoUrl?.trim() || "";
  const logoUrl = /^https:\/\//i.test(rawLogo)
    ? rawLogo
    : rawLogo.startsWith("/") && /^https:\/\//i.test(baseUrl)
      ? `${baseUrl}${rawLogo}`
      : null;
  const preinscriptionUrl = config.preinscriptionUrl?.trim() || id.preinscriptionUrl?.trim() || "";
  return {
    schoolName: id.shortName || id.name || "L’établissement",
    accent,
    logoUrl,
    contactPhone: config.contactPhone?.trim() || id.phone?.display?.trim() || null,
    preinscriptionUrl: /^https?:\/\//i.test(preinscriptionUrl) ? preinscriptionUrl : null,
  };
}

function scoreColor(n: number): string {
  if (n <= 6) return "#fee2e2";
  if (n <= 8) return "#fef3c7";
  return "#dcfce7";
}

/** Mail « un peu design », compatible messageries (tableaux + styles en ligne). */
export function buildAvisMailHtml(params: {
  kind: "note" | "absent";
  firstName: string;
  lastName: string;
  title: string;
  branding: MailBranding;
  /** Lien de note sans le paramètre n ; null pour l'aperçu. */
  rateBaseUrl: string | null;
}): string {
  const { branding: b } = params;
  const e = escapeHtml;
  const hello = [params.firstName, params.lastName].filter(Boolean).join(" ");
  const accent = b.accent;
  const header = b.logoUrl
    ? `<img src="${e(b.logoUrl)}" alt="${e(b.schoolName)}" style="max-height:56px;max-width:220px;display:block;margin:0 auto;" />`
    : `<div style="font-size:20px;font-weight:800;color:#ffffff;text-align:center;">${e(b.schoolName)}</div>`;
  const headerBg = b.logoUrl ? "#ffffff" : accent;

  const scoreCells = Array.from({ length: 11 }, (_, n) => {
    const href = params.rateBaseUrl ? `${params.rateBaseUrl}&n=${n}` : "#";
    return `<td style="padding:2px;"><a href="${e(href)}" style="display:block;width:34px;height:34px;line-height:34px;text-align:center;border-radius:8px;background:${scoreColor(n)};color:#0f172a;font-weight:700;font-size:15px;text-decoration:none;font-family:Arial,sans-serif;">${n}</a></td>`;
  }).join("");

  const noteBlock = `
    <p style="margin:0 0 8px;font-size:16px;font-weight:700;color:#0f172a;">Comment s’est passée votre visite&nbsp;?</p>
    <p style="margin:0 0 14px;font-size:14px;color:#475569;">Un clic suffit : de 0 (pas du tout satisfait) à 10 (très satisfait).</p>
    <table role="presentation" cellpadding="0" cellspacing="0" style="margin:0 auto 6px;border-collapse:separate;"><tr>${scoreCells}</tr></table>
    <table role="presentation" cellpadding="0" cellspacing="0" width="100%" style="max-width:420px;margin:0 auto 20px;"><tr>
      <td style="font-size:11px;color:#94a3b8;text-align:left;">Pas du tout satisfait</td>
      <td style="font-size:11px;color:#94a3b8;text-align:right;">Très satisfait</td>
    </tr></table>`;

  const intro =
    params.kind === "note"
      ? `<p style="margin:0 0 16px;font-size:15px;color:#334155;line-height:1.55;">Merci de l’intérêt que vous avez porté à nos <strong>${e(params.title)}</strong>. Votre avis nous aide à améliorer l’accueil des familles.</p>${noteBlock}`
      : `<p style="margin:0 0 16px;font-size:15px;color:#334155;line-height:1.55;">Vous étiez inscrits à nos <strong>${e(params.title)}</strong> mais n’avez peut-être pas pu venir. Ce n’est pas grave&nbsp;: nous restons à votre disposition pour vous présenter l’établissement et répondre à vos questions.</p>`;

  // La préinscription ne concerne que les élèves venant de l'extérieur : un élève déjà scolarisé
  // dans le groupe scolaire (ex. CM2 → 6e) passe par la réinscription.
  const interne = `<p style="margin:10px 0 0;padding:10px 12px;border-radius:10px;background:#f8fafc;font-size:13px;color:#475569;line-height:1.5;"><strong>Votre enfant est déjà scolarisé dans notre groupe scolaire</strong> (par exemple passage du CM2 à la 6e)&nbsp;? Pas de préinscription&nbsp;: il suffit de faire sa <strong>réinscription</strong>, qui vous est déjà ouverte.</p>`;
  const preinscription = b.preinscriptionUrl
    ? `<p style="margin:8px 0 6px;font-size:14px;color:#334155;text-align:center;">Votre enfant <strong>vient d’un autre établissement</strong>&nbsp;? Faites sa préinscription&nbsp;:</p>
       <table role="presentation" cellpadding="0" cellspacing="0" style="margin:0 auto 8px;"><tr><td style="border-radius:999px;background:${accent};">
         <a href="${e(b.preinscriptionUrl)}" style="display:inline-block;padding:13px 28px;font-size:15px;font-weight:700;color:#ffffff;text-decoration:none;font-family:Arial,sans-serif;">Faire ma préinscription</a>
       </td></tr></table>
       ${interne}`
    : interne;

  const contact = b.contactPhone
    ? `<p style="margin:16px 0 0;font-size:13px;color:#64748b;text-align:center;">Une question&nbsp;? Répondez simplement à cet e-mail ou appelez-nous au ${e(b.contactPhone)}.</p>`
    : `<p style="margin:16px 0 0;font-size:13px;color:#64748b;text-align:center;">Une question&nbsp;? Répondez simplement à cet e-mail.</p>`;

  return `<!DOCTYPE html><html lang="fr"><body style="margin:0;padding:0;background:#f1f5f9;">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="background:#f1f5f9;padding:24px 12px;font-family:Arial,Helvetica,sans-serif;">
<tr><td align="center">
  <table role="presentation" width="100%" cellpadding="0" cellspacing="0" style="max-width:560px;background:#ffffff;border-radius:16px;overflow:hidden;border:1px solid #e2e8f0;">
    <tr><td style="background:${headerBg};padding:22px 24px;border-bottom:4px solid ${accent};">${header}</td></tr>
    <tr><td style="padding:28px 28px 24px;">
      <p style="margin:0 0 14px;font-size:15px;color:#0f172a;">Bonjour${hello ? ` ${e(hello)}` : ""},</p>
      ${intro}
      ${preinscription}
      ${contact}
      <p style="margin:20px 0 0;font-size:14px;color:#0f172a;">À bientôt,<br/><strong>${e(b.schoolName)}</strong></p>
    </td></tr>
  </table>
</td></tr></table></body></html>`;
}

/** Envoie les mails réservés (tâche après réponse, contexte établissement fourni). */
export async function sendClaimedAvisMails(params: {
  etabId: string;
  title: string;
  audience: AvisAudience;
  claimed: ClaimedAvis[];
  baseUrl: string;
  actorName: string;
}): Promise<{ sent: number; failed: number }> {
  const db = getDb();
  const branding = await loadAvisBranding(params.baseUrl, params.etabId);
  const kind = params.audience === "absents" ? "absent" : "note";
  let sent = 0;
  let failed = 0;
  for (const row of params.claimed) {
    const where = and(eq(portesOuvertesAvis.etablissementId, params.etabId), eq(portesOuvertesAvis.id, row.id));
    try {
      let rateBaseUrl: string | null = null;
      let tokenHash: string | null = null;
      if (kind === "note") {
        const token = randomBytes(24).toString("base64url");
        tokenHash = hashToken(token);
        rateBaseUrl = `${params.baseUrl}/portes-ouvertes/avis?t=${encodeURIComponent(token)}`;
      }
      await db.update(portesOuvertesAvis).set({ tokenHash }).where(where);
      const ok = await sendPortesOuvertesMail({
        to: row.email,
        subject:
          kind === "note"
            ? `Votre avis sur nos ${params.title}`
            : `Vous n’avez pas pu venir à nos ${params.title} ?`,
        html: buildAvisMailHtml({
          kind,
          firstName: row.firstName,
          lastName: row.lastName,
          title: params.title,
          branding,
          rateBaseUrl,
        }),
      });
      if (ok) {
        await db
          .update(portesOuvertesAvis)
          .set({ sentAt: new Date(), sendingAt: null, sentByName: params.actorName })
          .where(where);
        sent += 1;
      } else {
        await db.update(portesOuvertesAvis).set({ sendingAt: null, tokenHash: null }).where(where);
        failed += 1;
      }
    } catch (err) {
      console.error("[portes-ouvertes avis] envoi", err instanceof Error ? err.message : "erreur");
      await db
        .update(portesOuvertesAvis)
        .set({ sendingAt: null, tokenHash: null })
        .where(where)
        .catch(() => undefined);
      failed += 1;
    }
  }
  return { sent, failed };
}

export type PublicAvisView = {
  firstName: string;
  title: string;
  schoolName: string;
  accent: string;
  score: number | null;
  comment: string;
  preinscriptionUrl: string | null;
};

async function findRowByToken(token: string) {
  if (!token || token.length < 20 || token.length > 100) return null;
  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) return null;
  const rows = await getDb()
    .select()
    .from(portesOuvertesAvis)
    .where(and(eq(portesOuvertesAvis.etablissementId, etabId), eq(portesOuvertesAvis.tokenHash, hashToken(token))))
    .limit(1);
  const row = rows[0];
  if (!row?.sentAt) return null;
  if (Date.now() - row.sentAt.getTime() > TOKEN_TTL_MS) return null;
  return row;
}

export async function viewAvisByToken(token: string, baseUrl: string): Promise<PublicAvisView | null> {
  const row = await findRowByToken(token);
  if (!row) return null;
  const [archive, branding] = await Promise.all([
    getPortesOuvertesArchive(row.archiveId),
    loadAvisBranding(baseUrl, row.etablissementId),
  ]);
  return {
    firstName: row.firstName,
    title: archive?.title || "Portes ouvertes",
    schoolName: branding.schoolName,
    accent: branding.accent,
    score: row.score,
    comment: row.comment ?? "",
    preinscriptionUrl: branding.preinscriptionUrl,
  };
}

/** Enregistre (ou remplace) la note d'une famille. */
export async function submitAvisByToken(token: string, score: number, comment: string): Promise<boolean> {
  const row = await findRowByToken(token);
  if (!row) return false;
  await getDb()
    .update(portesOuvertesAvis)
    .set({ score, comment: comment.trim() || null, answeredAt: new Date() })
    .where(and(eq(portesOuvertesAvis.etablissementId, row.etablissementId), eq(portesOuvertesAvis.id, row.id)));
  return true;
}
