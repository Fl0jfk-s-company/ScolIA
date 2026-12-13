import "server-only";

/**
 * Remplacements de surveillants — envoi des messages (e-mail, SMS, notification navigateur).
 * Aucun envoi ne fait échouer l'action métier ; chaque SMS est journalisé (numéro masqué, sans texte).
 */
import { listDirectoryMembers } from "@/app/lib/directory-members";
import { normalizeFrenchMobile } from "@/app/lib/sms/gsm";
import { loadAppConfig } from "@/app/lib/app-config";
import { createTenantTransporter, getTenantSmtpConfig, sendMailWithTimeout } from "@/app/lib/tenant-mail";
import { tenantAbsolutePath } from "@/app/lib/tenant-context";
import { sendSms, type SendSmsResult } from "@/app/lib/sms/send";
import { isOvhSmsConfigured } from "@/app/lib/sms/ovh";
import { readWebPushConfig } from "@/app/lib/web-push/config";
import { sendWebPushToUsers } from "@/app/lib/web-push/notify";
import {
  getDemandeDetail,
  getReglages,
  issueInvitations,
  RemplacementError,
  compterSmsTestDuJour,
  listDestinataires,
  logSmsEnvoi,
  markInvitationEnvoyee,
  markInvitationNotifiee,
  type AnnulationNotif,
  type DecisionOutcome,
  type RemplacementReglages,
} from "@/app/lib/remplacements-db";
import {
  buildEmailHtml,
  buildEmailSubject,
  buildEmailText,
  buildDecisionEmailHtml,
  buildDecisionEmailSubject,
  buildDecisionEmailText,
  buildDecisionPush,
  buildDecisionSms,
  buildPushContent,
  buildSmsText,
  type MessageDemande,
} from "@/app/lib/remplacements-messages";

export type SmsStatut = SendSmsResult["status"];
export type EnvoiActor = { userId: string; etablissementId: string; email: string };

export type ResultatEnvoi = {
  destinataireId: string;
  displayName: string;
  email: "envoye" | "echec" | "absent" | "desactive";
  sms: SmsStatut | "absent" | "desactive";
  push: "envoye" | "absent" | "desactive";
  /** Plus membre de l'annuaire : aucun lien émis, rien envoyé. */
  horsAnnuaire?: boolean;
};

/** Plafond atteint : à traduire en 429 par la route. */
export class QuotaDepasseError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "QuotaDepasseError";
  }
}

export const MAX_DESTINATAIRES_PAR_ENVOI = 60;
const LOT_PARALLELE = 8;
const TEST_SMS_PAR_JOUR_UTILISATEUR = 5;
const TEST_SMS_PAR_JOUR_ETABLISSEMENT = 20;

type Mailer = (m: { to: string; subject: string; text: string; html: string; replyTo?: string }) => Promise<boolean>;

async function ouvrirMessagerie(): Promise<{ send: Mailer; ecole: string } | null> {
  const smtp = await getTenantSmtpConfig();
  const transporter = smtp ? await createTenantTransporter() : null;
  if (!smtp || !transporter) {
    console.warn("[remplacements] SMTP non configuré.");
    return null;
  }
  const bundle = await loadAppConfig();
  const ecole = bundle.identity.shortName || bundle.identity.name || "Établissement";
  const send: Mailer = async (m) => {
    try {
      await sendMailWithTimeout(transporter, {
        from: `"${ecole.replace(/["\r\n]/g, "")}" <${smtp.user}>`,
        to: m.to,
        replyTo: m.replyTo || undefined,
        subject: m.subject.replace(/[\r\n]+/g, " "),
        text: m.text,
        html: m.html,
      });
      return true;
    } catch (e) {
      console.error("[remplacements] e-mail en échec", e instanceof Error ? e.message : "erreur");
      return false;
    }
  };
  return { send, ecole };
}

async function envoyerSmsJournalise(args: {
  to: string;
  message: string;
  reglages: RemplacementReglages;
  referenceId: string | null;
  finalite: string;
}): Promise<SendSmsResult> {
  const mode = args.reglages.smsModeEssai ? "essai" : "reel";
  let r: SendSmsResult;
  try {
    r = await sendSms({ to: args.to, message: args.message, sender: args.reglages.smsExpediteur, mode });
  } catch (e) {
    console.error("[remplacements] SMS en échec", e instanceof Error ? e.message : "erreur");
    r = { status: "echec", segments: 1, masked: "", error: "Erreur d'envoi" };
  }
  if (r.status !== "invalide" || args.to.trim()) {
    try {
      await logSmsEnvoi({
        finalite: args.finalite,
        referenceId: args.referenceId,
        phone: args.to,
        segments: "segments" in r ? r.segments : 1,
        mode,
        statut:
          r.status === "essai" || r.status === "envoye"
            ? "envoye"
            : r.status === "non_configure"
              ? "non_configure"
              : "echec",
        providerId: r.status === "envoye" ? r.ids.join(",") : null,
        erreur: "error" in r ? (r.status === "incertain" ? `incertain : ${r.error}` : r.error) : null,
      });
    } catch (e) {
      console.error("[remplacements] journal SMS en échec", e instanceof Error ? e.message : "erreur");
    }
  }
  return r;
}

/**
 * Crée/renouvelle les invitations puis envoie selon les canaux demandés.
 * SMS : seulement si le réglage est actif, le canal demandé et un portable connu. Un SMS « incertain » ne
 * déclenche aucun renvoi. L'e-mail part toujours s'il est demandé, même si le SMS échoue.
 */
export async function envoyerInvitations(args: {
  demandeId: string;
  destinataireIds: string[];
  canaux: { email: boolean; sms: boolean; push: boolean };
  actor: EnvoiActor;
}): Promise<ResultatEnvoi[]> {
  const { demandeId, canaux, actor } = args;
  const [reglages, detail] = await Promise.all([getReglages(actor.etablissementId), getDemandeDetail(demandeId)]);
  const demande: MessageDemande = {
    date: detail.date,
    remplaceLabel: detail.remplaceLabel,
    note: detail.note,
    creneaux: detail.creneaux.map((c) => ({ debut: c.debut, fin: c.fin, mission: c.mission, lieu: c.lieu })),
  };
  const ids = [...new Set(args.destinataireIds)];
  if (ids.length > MAX_DESTINATAIRES_PAR_ENVOI) {
    throw new RemplacementError(`Pas plus de ${MAX_DESTINATAIRES_PAR_ENVOI} destinataires par envoi.`);
  }
  // Croisement avec l'annuaire AVANT toute émission de jeton.
  const destsActifs = new Map((await listDestinataires({ includeInactifs: true })).map((d) => [d.id, d]));
  const membres = new Map(
    (await listDirectoryMembers()).filter((m) => !m.pending && m.externalUserId).map((m) => [m.externalUserId, m]),
  );
  const horsAnnuaire = new Set<string>();
  for (const id of ids) {
    const d = destsActifs.get(id);
    if (d && !membres.has(d.userId)) horsAnnuaire.add(id);
  }
  const aEmettre = ids.filter((id) => !horsAnnuaire.has(id));
  const issued = aEmettre.length ? await issueInvitations(demandeId, aEmettre) : [];
  const mailer = canaux.email ? await ouvrirMessagerie() : null;
  const pushOk = canaux.push && Boolean(readWebPushConfig());
  const push = buildPushContent(demande);
  const userIdByDest = new Map([...destsActifs].map(([id, d]) => [id, d.userId]));

  const traiter = async (inv: (typeof issued)[number]): Promise<ResultatEnvoi> => {
    const membre = membres.get(userIdByDest.get(inv.destinataireId) ?? "");
    const emailActuel = (membre?.email || inv.email || "").trim();
    const path = `/remplacement-reponse/${inv.token}`;
    const link = await tenantAbsolutePath(path);
    const reussis: string[] = [];
    const res: ResultatEnvoi = {
      destinataireId: inv.destinataireId,
      displayName: inv.displayName,
      email: "desactive",
      sms: "desactive",
      push: "desactive",
    };

    if (canaux.sms && reglages.smsActif) {
      if (!inv.phoneMobile) res.sms = "absent";
      else {
        const r = await envoyerSmsJournalise({
          to: inv.phoneMobile,
          message: buildSmsText(demande, link),
          reglages,
          referenceId: demandeId,
          finalite: "remplacement",
        });
        res.sms = r.status;
        if (r.status === "envoye") reussis.push("sms");
      }
    }

    if (canaux.email) {
      if (!emailActuel) res.email = "absent";
      else if (!mailer) res.email = "echec";
      else {
        const ok = await mailer.send({
          to: emailActuel,
          subject: buildEmailSubject(demande),
          text: buildEmailText(demande, link, mailer.ecole),
          html: buildEmailHtml(demande, link, mailer.ecole),
          replyTo: actor.email || undefined,
        });
        res.email = ok ? "envoye" : "echec";
        if (ok) reussis.push("email");
      }
    }

    if (canaux.push) {
      const userId = userIdByDest.get(inv.destinataireId) ?? null;
      // Renvoi sans autre canal livré : le nouveau lien ne serait pas activé, donc inutilisable dans la notification.
      if (!pushOk || !userId || (inv.dejaEnvoyee && reussis.length === 0)) res.push = "absent";
      else {
        // sendWebPushToUsers ne renvoie aucune preuve de livraison : « proposée » seulement, jamais comptée
        // comme canal réussi (sentAt / lien activé).
        await sendWebPushToUsers({
          etablissementId: actor.etablissementId,
          userIds: [userId],
          payload: { kind: "signal", title: push.title, body: push.body, url: path, tag: `remplacement-${demandeId}` },
        });
        res.push = "envoye";
      }
    }

    if (reussis.length) {
      try {
        // Renvoi : le nouveau lien n'est activé (ancien remplacé) que maintenant, car un canal a livré.
        await markInvitationEnvoyee(inv.invitationId, reussis, inv.dejaEnvoyee ? inv.tokenHash : undefined);
      } catch (e) {
        console.error("[remplacements] markInvitationEnvoyee", e instanceof Error ? e.message : "erreur");
      }
    }
    return res;
  };

  const traites = new Map<string, ResultatEnvoi>();
  for (let i = 0; i < issued.length; i += LOT_PARALLELE) {
    const lot = await Promise.all(issued.slice(i, i + LOT_PARALLELE).map(traiter));
    for (const r of lot) traites.set(r.destinataireId, r);
  }
  return ids.map((id) => {
    const r = traites.get(id);
    if (r) return r;
    return {
      destinataireId: id,
      displayName: destsActifs.get(id)?.displayName ?? "",
      email: "absent" as const,
      sms: "absent" as const,
      push: "absent" as const,
      horsAnnuaire: true,
    };
  });
}

export type ResultatNotification = {
  destinataireId: string;
  displayName: string;
  issue: "retenu" | "non_retenu" | "annule";
  email: ResultatEnvoi["email"];
  sms: ResultatEnvoi["sms"];
  push: ResultatEnvoi["push"];
  /** Plus membre de l'annuaire : rien envoyé. */
  horsAnnuaire?: boolean;
};

type Canaux = { email: boolean; sms: boolean; push: boolean };

type ANotifier = {
  invitationId: string;
  destinataireId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
  issue: "retenu" | "non_retenu" | "annule";
  /** Créneaux attribués (retenu) ; vide sinon. */
  creneauIds: string[];
};

/** Même règles que envoyerInvitations, sans lien : SMS journalisé, e-mail à l'adresse actuelle de l'annuaire, push. */
async function notifierIssues(args: {
  demandeId: string;
  items: ANotifier[];
  canaux: Canaux;
  actor: EnvoiActor;
}): Promise<ResultatNotification[]> {
  const { demandeId, items, canaux, actor } = args;
  if (!items.length) return [];
  const [reglages, detail] = await Promise.all([getReglages(actor.etablissementId), getDemandeDetail(demandeId)]);
  const destsParId = new Map((await listDestinataires({ includeInactifs: true })).map((d) => [d.id, d]));
  const membres = new Map(
    (await listDirectoryMembers()).filter((m) => !m.pending && m.externalUserId).map((m) => [m.externalUserId, m]),
  );
  const mailer = canaux.email ? await ouvrirMessagerie() : null;
  const pushOk = canaux.push && Boolean(readWebPushConfig());

  const traiter = async (it: ANotifier): Promise<ResultatNotification> => {
    const dest = destsParId.get(it.destinataireId);
    if (dest && !membres.has(dest.userId)) {
      // Même garde qu'envoyerInvitations : plus dans l'annuaire, rien n'est envoyé (ni marqué notifié).
      return { destinataireId: it.destinataireId, displayName: it.displayName, issue: it.issue, email: "absent", sms: "absent", push: "absent", horsAnnuaire: true };
    }
    const demande: MessageDemande = {
      date: detail.date,
      remplaceLabel: detail.remplaceLabel,
      note: detail.note,
      creneaux: detail.creneaux
        .filter((c) => (it.issue === "retenu" ? it.creneauIds.includes(c.id) : true))
        .map((c) => ({ debut: c.debut, fin: c.fin, mission: c.mission, lieu: c.lieu })),
    };
    const userId = destsParId.get(it.destinataireId)?.userId ?? null;
    const membre = membres.get(userId ?? "");
    const emailActuel = (membre?.email || it.email || "").trim();
    const reussis: string[] = [];
    const res: ResultatNotification = {
      destinataireId: it.destinataireId,
      displayName: it.displayName,
      issue: it.issue,
      email: "desactive",
      sms: "desactive",
      push: "desactive",
    };

    if (canaux.sms && reglages.smsActif) {
      if (!it.phoneMobile) res.sms = "absent";
      else {
        const r = await envoyerSmsJournalise({
          to: it.phoneMobile,
          message: buildDecisionSms(it.issue, demande),
          reglages,
          referenceId: demandeId,
          finalite: it.issue === "annule" ? "remplacement-annulation" : "remplacement-decision",
        });
        res.sms = r.status;
        if (r.status === "envoye") reussis.push("sms");
      }
    }

    if (canaux.email) {
      if (!emailActuel) res.email = "absent";
      else if (!mailer) res.email = "echec";
      else {
        const ok = await mailer.send({
          to: emailActuel,
          subject: buildDecisionEmailSubject(it.issue, demande),
          text: buildDecisionEmailText(it.issue, demande, mailer.ecole),
          html: buildDecisionEmailHtml(it.issue, demande, mailer.ecole),
          replyTo: actor.email || undefined,
        });
        res.email = ok ? "envoye" : "echec";
        if (ok) reussis.push("email");
      }
    }

    if (canaux.push) {
      if (!pushOk || !userId) res.push = "absent";
      else {
        try {
          const p = buildDecisionPush(it.issue, demande);
          await sendWebPushToUsers({
            etablissementId: actor.etablissementId,
            userIds: [userId],
            payload: { kind: "signal", title: p.title, body: p.body, url: "/", tag: `remplacement-${demandeId}` },
          });
          // Pas de preuve de livraison : jamais compté comme canal réussi (notifiedAt).
          res.push = "envoye";
        } catch (e) {
          console.error("[remplacements] push en échec", e instanceof Error ? e.message : "erreur");
          res.push = "absent";
        }
      }
    }

    if (reussis.length) {
      try {
        await markInvitationNotifiee(it.invitationId);
      } catch (e) {
        console.error("[remplacements] markInvitationNotifiee", e instanceof Error ? e.message : "erreur");
      }
    }
    return res;
  };

  const out: ResultatNotification[] = [];
  for (let i = 0; i < items.length; i += LOT_PARALLELE) {
    out.push(...(await Promise.all(items.slice(i, i + LOT_PARALLELE).map(traiter))));
  }
  return out;
}

/**
 * Prévient les personnes de la décision. Ne traite que les invitations pas encore notifiées de cette issue ;
 * si prevenirNonRetenus est faux, les personnes jamais retenues ne reçoivent rien (et restent non notifiées) ; une personne retenue puis retirée est toujours prévenue.
 */
export async function notifierDecision(args: {
  demandeId: string;
  outcomes: DecisionOutcome[];
  canaux: Canaux;
  prevenirNonRetenus?: boolean;
  actor: EnvoiActor;
}): Promise<ResultatNotification[]> {
  const items: ANotifier[] = args.outcomes
    // Une personne retenue puis retirée (etaitRetenu) est toujours prévenue ; la case ne concerne que les autres.
    .filter((o) => !o.dejaNotifie && (o.issue === "retenu" || o.etaitRetenu || args.prevenirNonRetenus !== false))
    .map((o) => ({ ...o, issue: o.issue }));
  return notifierIssues({ demandeId: args.demandeId, items, canaux: args.canaux, actor: args.actor });
}

/** Prévient de l'annulation les personnes qui avaient reçu la demande. */
export async function notifierAnnulation(args: {
  demandeId: string;
  notifs: AnnulationNotif[];
  canaux: Canaux;
  actor: EnvoiActor;
}): Promise<ResultatNotification[]> {
  const items: ANotifier[] = args.notifs.map((n) => ({ ...n, issue: "annule" as const, creneauIds: [] }));
  return notifierIssues({ demandeId: args.demandeId, items, canaux: args.canaux, actor: args.actor });
}

/** Message de test envoyé à l'utilisateur connecté (e-mail de son compte, ou numéro fourni pour le SMS). */
export async function envoyerTest(args: {
  canal: "email" | "sms";
  phone?: string;
  actor: EnvoiActor;
}): Promise<{ ok: boolean; statut: string; detail: string }> {
  const { actor } = args;
  if (args.canal === "email") {
    if (!actor.email) return { ok: false, statut: "absent", detail: "Votre compte n'a pas d'adresse e-mail." };
    const mailer = await ouvrirMessagerie();
    if (!mailer) return { ok: false, statut: "echec", detail: "L'envoi d'e-mails n'est pas configuré." };
    const demande: MessageDemande = {
      date: new Date().toISOString().slice(0, 10),
      remplaceLabel: "(message de test)",
      creneaux: [{ debut: "08:00", fin: "12:00", mission: "Surveillance", lieu: "Cour" }],
    };
    const link = await tenantAbsolutePath("/remplacement-reponse/test");
    const ok = await mailer.send({
      to: actor.email,
      subject: "Test — " + buildEmailSubject(demande),
      text: buildEmailText(demande, link, mailer.ecole),
      html: buildEmailHtml(demande, link, mailer.ecole),
    });
    return ok
      ? { ok: true, statut: "envoye", detail: `E-mail de test envoyé à ${actor.email}.` }
      : { ok: false, statut: "echec", detail: "L'e-mail n'a pas pu être envoyé." };
  }
  const phone = String(args.phone || "").trim();
  if (!phone) return { ok: false, statut: "invalide", detail: "Indiquez un numéro de portable." };
  if (!normalizeFrenchMobile(phone)) {
    return { ok: false, statut: "invalide", detail: "Numéro invalide : un portable français (06 ou 07) est nécessaire." };
  }
  const q = await compterSmsTestDuJour(actor.userId);
  if (q.utilisateur >= TEST_SMS_PAR_JOUR_UTILISATEUR) {
    throw new QuotaDepasseError(`Limite atteinte : ${TEST_SMS_PAR_JOUR_UTILISATEUR} SMS de test par jour et par personne. Réessayez demain.`);
  }
  if (q.etablissement >= TEST_SMS_PAR_JOUR_ETABLISSEMENT) {
    throw new QuotaDepasseError(`Limite atteinte : ${TEST_SMS_PAR_JOUR_ETABLISSEMENT} SMS de test par jour pour l'établissement. Réessayez demain.`);
  }
  const reglages = await getReglages(actor.etablissementId);
  const r = await envoyerSmsJournalise({
    to: phone,
    message: "ScolIA : SMS de test des remplacements. Tout fonctionne.",
    reglages,
    referenceId: actor.userId,
    finalite: "remplacement-test",
  });
  const detail: Record<SmsStatut, string> = {
    essai: "Mode essai : aucun SMS réel envoyé (écrit dans le journal).",
    non_configure: "Le compte SMS (OVH) n'est pas encore configuré sur le serveur.",
    invalide: "error" in r ? r.error : "Numéro ou expéditeur invalide.",
    envoye: "SMS de test envoyé.",
    incertain: "Envoi incertain : vérifiez votre téléphone avant de réessayer.",
    echec: "Le SMS n'a pas pu être envoyé.",
  };
  return { ok: r.status === "envoye" || r.status === "essai", statut: r.status, detail: detail[r.status] };
}

export { isOvhSmsConfigured };
