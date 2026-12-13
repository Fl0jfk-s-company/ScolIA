import "server-only";

import { loadAppConfig } from "@/app/lib/app-config";
import { keepStaffNotifyEmails } from "@/app/lib/partenariats-staff";
import type {
  PartenariatInscriptionRecord,
  PartenariatOffreRecord,
} from "@/app/lib/partenariats-types";
import {
  createTenantTransporter,
  getTenantSmtpConfig,
  sendMailWithTimeout,
} from "@/app/lib/tenant-mail";
import { issueFamilyLink, type FamilyRecipient } from "@/app/lib/partenariats-parcours-db";

async function mailContext() {
  const smtp = await getTenantSmtpConfig();
  const transporter = await createTenantTransporter();
  if (!smtp || !transporter) return null;
  const bundle = await loadAppConfig();
  const school = bundle.identity.shortName || bundle.identity.name || "Établissement";
  return { transporter, school, from: `"${school}" <${smtp.user}>` };
}

function dossierButton(link: string): string {
  return `<p style="margin:20px 0"><a href="${escapeHtml(link)}" style="background:#0369a1;color:#fff;padding:10px 16px;border-radius:8px;text-decoration:none;font-weight:bold">Voir le dossier de mon enfant</a></p>
      <p style="color:#64748b;font-size:12px">Ce lien est personnel : ne le transférez pas.</p>`;
}

export async function notifyPartenariatInscription(params: {
  offre: PartenariatOffreRecord;
  inscription: PartenariatInscriptionRecord;
  dossierLink?: string | null;
}): Promise<void> {
  const { offre, inscription, dossierLink } = params;
  try {
    const ctx = await mailContext();
    if (!ctx) return;
    const { transporter, school, from } = ctx;

    const parentHtml = `
      <p>Bonjour ${escapeHtml(inscription.parentFirstName)},</p>
      <p>Nous avons bien reçu l’inscription de <strong>${escapeHtml(inscription.eleveFirstName)} ${escapeHtml(inscription.eleveLastName)}</strong> à l’offre <strong>${escapeHtml(offre.title)}</strong>.</p>
      <p>Elle doit maintenant être validée par l’établissement.${dossierLink ? " Vous pouvez suivre à tout moment son avancement, les réunions et les prochaines étapes :" : " L’établissement vous recontactera si des précisions sont nécessaires."}</p>
      ${dossierLink ? dossierButton(dossierLink) : ""}
      <p>Cordialement,<br/>${escapeHtml(school)}</p>
    `;
    await sendMailWithTimeout(transporter, {
      from,
      to: inscription.parentEmail,
      subject: `[${school}] Inscription reçue — ${offre.title}`,
      html: parentHtml,
    });

    const notifyTo = await keepStaffNotifyEmails(offre.notifyEmail);
    if (notifyTo.length) {
      const adminHtml = `
        <p>Nouvelle inscription — <strong>${escapeHtml(offre.title)}</strong></p>
        <ul>
          <li>Élève : ${escapeHtml(inscription.eleveFirstName)} ${escapeHtml(inscription.eleveLastName)} (${escapeHtml(inscription.eleveNiveau || "—")} / ${escapeHtml(inscription.eleveClasse || "—")})</li>
          <li>Parent : ${escapeHtml(inscription.parentFirstName)} ${escapeHtml(inscription.parentLastName)}</li>
          <li>E-mail : ${escapeHtml(inscription.parentEmail)}</li>
          <li>Tél. : ${escapeHtml(inscription.parentPhone || "—")}</li>
        </ul>
      `;
      await sendMailWithTimeout(transporter, {
        from,
        to: notifyTo,
        subject: `[Partenariats] Inscription — ${offre.title}`,
        html: adminHtml,
      });
    }
  } catch (e) {
    console.error("[partenariats-mail]", e);
  }
}

export type FamilyMailKind =
  | { kind: "validee" }
  | { kind: "refusee" }
  | { kind: "lien" }
  | { kind: "etape"; etapeTitle: string; etapeDescription: string }
  | { kind: "creneau_annule"; creneauxLabel: string; when: string; reason: string }
  | { kind: "creneau_modifie"; creneauxLabel: string; when: string }
  | { kind: "creneau_place"; creneauxLabel: string; when: string };

function familyMailContent(m: FamilyMailKind, eleve: string): { subject: string; body: string } {
  switch (m.kind) {
    case "validee":
      return {
        subject: "Inscription validée",
        body: `<p>L’inscription de <strong>${eleve}</strong> a été <strong>validée</strong> par l’établissement.</p>`,
      };
    case "refusee":
      return {
        subject: "Inscription non retenue",
        body: `<p>L’inscription de <strong>${eleve}</strong> n’a pas pu être retenue. N’hésitez pas à contacter l’établissement pour en savoir plus.</p>`,
      };
    case "lien":
      return {
        subject: "Lien vers le dossier de votre enfant",
        body: `<p>Voici le lien pour suivre le dossier de <strong>${eleve}</strong>.</p>`,
      };
    case "etape":
      return {
        subject: `Nouvelle étape : ${m.etapeTitle}`,
        body: `<p>Le parcours de <strong>${eleve}</strong> passe à l’étape <strong>${escapeHtml(m.etapeTitle)}</strong>.</p>${
          m.etapeDescription ? `<p>${escapeHtml(m.etapeDescription).replace(/\n/g, "<br/>")}</p>` : ""
        }`,
      };
    case "creneau_annule":
      return {
        subject: `${m.creneauxLabel} annulé — à replacer`,
        body: `<p>Le ${escapeHtml(m.creneauxLabel.toLowerCase())} de <strong>${eleve}</strong> prévu le <strong>${escapeHtml(m.when)}</strong> est <strong>annulé</strong>${
          m.reason ? ` (${escapeHtml(m.reason)})` : ""
        }.</p><p>Merci de choisir un autre créneau depuis le dossier.</p>`,
      };
    case "creneau_modifie":
      return {
        subject: `${m.creneauxLabel} modifié`,
        body: `<p>Le ${escapeHtml(m.creneauxLabel.toLowerCase())} de <strong>${eleve}</strong> a été modifié : il a désormais lieu le <strong>${escapeHtml(m.when)}</strong>.</p>`,
      };
    case "creneau_place":
      return {
        subject: `${m.creneauxLabel} : nouveau créneau`,
        body: `<p><strong>${eleve}</strong> a été placé(e) sur le ${escapeHtml(m.creneauxLabel.toLowerCase())} du <strong>${escapeHtml(m.when)}</strong>.</p>`,
      };
  }
}

/** Prévient des familles, chacune avec un lien personnel neuf vers son dossier. Ne lève jamais. */
export async function notifyFamilies(
  recipients: FamilyRecipient[],
  offreTitle: string,
  m: FamilyMailKind,
): Promise<{ sent: number; failed: number }> {
  let sent = 0;
  let failed = 0;
  if (!recipients.length) return { sent, failed };
  let ctx: Awaited<ReturnType<typeof mailContext>> = null;
  try {
    ctx = await mailContext();
  } catch (e) {
    console.error("[partenariats-mail] contexte", e);
  }
  if (!ctx) return { sent, failed: recipients.length };
  for (const r of recipients) {
    try {
      const link = await issueFamilyLink(r.inscriptionId);
      const eleve = `${escapeHtml(r.eleveFirstName)} ${escapeHtml(r.eleveLastName)}`;
      const { subject, body } = familyMailContent(m, eleve);
      await sendMailWithTimeout(ctx.transporter, {
        from: ctx.from,
        to: r.parentEmail,
        subject: `[${ctx.school}] ${offreTitle} — ${subject}`,
        html: `<p>Bonjour ${escapeHtml(r.parentFirstName)},</p>${body}${dossierButton(link)}<p>Cordialement,<br/>${escapeHtml(ctx.school)}</p>`,
      });
      sent++;
    } catch (e) {
      failed++;
      console.error("[partenariats-mail] famille", e);
    }
  }
  return { sent, failed };
}

/** Date lisible en heure de Paris (« jeudi 12 mars à 14:00 »). */
export function formatWhenParis(iso: string | Date): string {
  const d = typeof iso === "string" ? new Date(iso) : iso;
  return d.toLocaleString("fr-FR", {
    timeZone: "Europe/Paris",
    weekday: "long",
    day: "numeric",
    month: "long",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

/** Code d’accès à l’inscription en ligne. Renvoie false si l’envoi a échoué. */
export async function sendFamilleAccesCode(params: {
  email: string;
  code: string;
  offreTitle: string;
}): Promise<boolean> {
  try {
    const ctx = await mailContext();
    if (!ctx) return false;
    const { transporter, school, from } = ctx;
    const html = `
      <p>Bonjour,</p>
      <p>Voici votre code pour inscrire votre enfant à <strong>${escapeHtml(params.offreTitle)}</strong> :</p>
      <p style="font-size:28px;font-weight:bold;letter-spacing:6px;margin:16px 0">${escapeHtml(params.code)}</p>
      <p>Ce code est valable 15 minutes. Il confirme que c’est bien vous qui signez l’inscription.</p>
      <p style="color:#64748b;font-size:12px">Si vous n’êtes pas à l’origine de cette demande, ignorez ce message.</p>
      <p>Cordialement,<br/>${escapeHtml(school)}</p>
    `;
    await sendMailWithTimeout(transporter, {
      from,
      to: params.email,
      subject: `[${school}] Votre code d’inscription — ${params.offreTitle}`,
      html,
    });
    return true;
  } catch (e) {
    console.error("[partenariats-mail] code", e);
    return false;
  }
}
