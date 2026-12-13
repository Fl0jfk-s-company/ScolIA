/**
 * Remplacements de surveillants — mise en forme des messages (pure : aucun accès serveur ni base).
 * SMS court (sans nom de la personne remplacée : lisible sur écran verrouillé), e-mail HTML + texte.
 */
import { smsSegments, toGsmText } from "@/app/lib/sms/gsm";

export type MessageCreneau = { debut: string; fin: string; mission?: string; lieu?: string };

export type MessageDemande = {
  /** AAAA-MM-JJ */
  date: string;
  remplaceLabel?: string;
  note?: string;
  creneaux: MessageCreneau[];
};

const JOURS_COURTS = ["dim", "lun", "mar", "mer", "jeu", "ven", "sam"];
const JOURS_LONGS = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
const MOIS = [
  "janvier", "février", "mars", "avril", "mai", "juin",
  "juillet", "août", "septembre", "octobre", "novembre", "décembre",
];

function parseDate(dateIso: string): { y: number; m: number; d: number; dow: number } | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(dateIso);
  if (!m) return null;
  const y = Number(m[1]);
  const mo = Number(m[2]);
  const d = Number(m[3]);
  const dow = new Date(Date.UTC(y, mo - 1, d)).getUTCDay();
  return { y, m: mo, d, dow };
}

/** « lun 15/12 » */
export function formatJourCourt(dateIso: string): string {
  const p = parseDate(dateIso);
  if (!p) return dateIso;
  return `${JOURS_COURTS[p.dow]} ${String(p.d).padStart(2, "0")}/${String(p.m).padStart(2, "0")}`;
}

/** « lundi 15 décembre 2025 » */
export function formatDateLongue(dateIso: string): string {
  const p = parseDate(dateIso);
  if (!p) return dateIso;
  return `${JOURS_LONGS[p.dow]} ${p.d === 1 ? "1er" : p.d} ${MOIS[p.m - 1]} ${p.y}`;
}

/** « 08:00 » -> « 8h », « 08:30 » -> « 8h30 » */
export function formatHeure(hhmm: string): string {
  const m = /^(\d{2}):(\d{2})$/.exec(hhmm);
  if (!m) return hhmm;
  const h = String(Number(m[1]));
  return m[2] === "00" ? `${h}h` : `${h}h${m[2]}`;
}

/** « 8h-12h » */
export function formatPlage(c: Pick<MessageCreneau, "debut" | "fin">): string {
  return `${formatHeure(c.debut)}-${formatHeure(c.fin)}`;
}

function sortedCreneaux(creneaux: MessageCreneau[]): MessageCreneau[] {
  return [...creneaux].sort((a, b) => a.debut.localeCompare(b.debut));
}

/** SMS : tient en 1 segment GSM si c'est possible, en raccourcissant les plages puis le libellé. */
export function buildSmsText(demande: MessageDemande, link: string): string {
  const jour = formatJourCourt(demande.date);
  const cs = sortedCreneaux(demande.creneaux);
  const plages = cs.map(formatPlage).join(", ");
  const enveloppe = cs.length ? `${formatHeure(cs[0].debut)}-${formatHeure(cs[cs.length - 1].fin)}` : "";
  const candidats = [
    `Remplacement ${jour} ${plages}. Dispo ? Repondez : ${link}`,
    `Remplacement ${jour} ${enveloppe}. Dispo ? Repondez : ${link}`,
    `Remplacement ${jour} ${enveloppe}. Dispo ? ${link}`,
    `Remplacement ${jour}. Dispo ? ${link}`,
  ];
  for (const c of candidats) {
    if (smsSegments(toGsmText(c)) <= 1) return c;
  }
  return candidats[candidats.length - 1];
}

export function smsSegmentCount(text: string): number {
  return smsSegments(toGsmText(text));
}

export function escapeHtml(v: string): string {
  return String(v)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function buildEmailSubject(demande: MessageDemande): string {
  return `Remplacement le ${formatDateLongue(demande.date)} — êtes-vous disponible ?`;
}

function creneauLine(c: MessageCreneau): string {
  const extra = [c.mission?.trim(), c.lieu?.trim()].filter(Boolean).join(" · ");
  return `${formatPlage(c)}${extra ? ` — ${extra}` : ""}`;
}

export function buildEmailText(demande: MessageDemande, link: string, ecole: string): string {
  const cs = sortedCreneaux(demande.creneaux);
  const lines = [
    "Bonjour,",
    "",
    `Nous cherchons un remplaçant le ${formatDateLongue(demande.date)}.`,
    "",
    "Créneaux :",
    ...cs.map((c) => `- ${creneauLine(c)}`),
  ];
  if (demande.remplaceLabel?.trim()) lines.push("", `Personne remplacée : ${demande.remplaceLabel.trim()}`);
  if (demande.note?.trim()) lines.push("", `Précisions : ${demande.note.trim()}`);
  lines.push(
    "",
    `Pour répondre (disponible ou non), ouvrez votre lien : ${link}`,
    "Ce lien est personnel : merci de ne pas le transmettre.",
    "",
    "Cordialement,",
    ecole,
  );
  return lines.join("\n");
}

export function buildEmailHtml(demande: MessageDemande, link: string, ecole: string): string {
  const cs = sortedCreneaux(demande.creneaux);
  const items = cs.map((c) => `<li style="margin:4px 0">${escapeHtml(creneauLine(c))}</li>`).join("");
  const remplace = demande.remplaceLabel?.trim()
    ? `<p style="margin:12px 0 0"><strong>Personne remplacée :</strong> ${escapeHtml(demande.remplaceLabel.trim())}</p>`
    : "";
  const note = demande.note?.trim()
    ? `<p style="margin:12px 0 0"><strong>Précisions :</strong> ${escapeHtml(demande.note.trim())}</p>`
    : "";
  const href = escapeHtml(link);
  return `<div style="font-family:Arial,Helvetica,sans-serif;font-size:15px;color:#1f2937;max-width:560px">
<p>Bonjour,</p>
<p>Nous cherchons un remplaçant le <strong>${escapeHtml(formatDateLongue(demande.date))}</strong>.</p>
<p style="margin:12px 0 4px"><strong>Créneaux :</strong></p>
<ul style="margin:0;padding-left:20px">${items}</ul>
${remplace}${note}
<p style="margin:20px 0"><a href="${href}" style="background:#1d4ed8;color:#ffffff;text-decoration:none;padding:10px 20px;border-radius:6px;display:inline-block">Répondre</a></p>
<p style="font-size:13px;color:#6b7280">Ce lien est personnel : merci de ne pas le transmettre.<br>Si le bouton ne s'ouvre pas : ${href}</p>
<p>Cordialement,<br>${escapeHtml(ecole)}</p>
</div>`;
}

export function buildPushContent(demande: MessageDemande): { title: string; body: string } {
  return {
    title: "Demande de remplacement",
    body: `${formatJourCourt(demande.date)} : êtes-vous disponible ? Touchez pour répondre.`,
  };
}

/* ─────────────── Décision et annulation ─────────────── */

export type DecisionKind = "retenu" | "non_retenu" | "annule";

function smsPremierQuiTient(candidats: string[]): string {
  for (const c of candidats) {
    if (smsSegments(toGsmText(c)) <= 1) return c;
  }
  return candidats[candidats.length - 1];
}

function enveloppe(cs: MessageCreneau[]): string {
  return cs.length ? `${formatHeure(cs[0].debut)}-${formatHeure(cs[cs.length - 1].fin)}` : "";
}

/**
 * SMS « retenu » : sans lien ni nom de la personne remplacée. `demande.creneaux` = créneaux ATTRIBUÉS à la personne.
 */
export function buildSmsRetenu(demande: MessageDemande): string {
  const jour = formatJourCourt(demande.date);
  const cs = sortedCreneaux(demande.creneaux);
  const plages = cs.map(formatPlage).join(", ");
  return smsPremierQuiTient([
    `Confirme : remplacement ${jour} ${plages}. Merci !`,
    `Confirme : remplacement ${jour} ${enveloppe(cs)}. Merci !`,
    `Confirme : remplacement ${jour}. Merci !`,
  ]);
}

export function buildSmsNonRetenu(demande: Pick<MessageDemande, "date">): string {
  return `Remplacement ${formatJourCourt(demande.date)} pourvu. Merci pour votre reponse.`;
}

export function buildSmsAnnulation(demande: Pick<MessageDemande, "date">): string {
  return `Remplacement ${formatJourCourt(demande.date)} annule. Merci.`;
}

export function buildDecisionSms(kind: DecisionKind, demande: MessageDemande): string {
  return kind === "retenu"
    ? buildSmsRetenu(demande)
    : kind === "non_retenu"
      ? buildSmsNonRetenu(demande)
      : buildSmsAnnulation(demande);
}

export function buildDecisionEmailSubject(kind: DecisionKind, demande: Pick<MessageDemande, "date">): string {
  const d = formatDateLongue(demande.date);
  return kind === "retenu"
    ? `Remplacement le ${d} — vous êtes retenu(e)`
    : kind === "non_retenu"
      ? `Remplacement le ${d} — poste pourvu`
      : `Remplacement le ${d} — demande annulée`;
}

/** `demande.creneaux` : pour « retenu », les créneaux attribués à la personne (détail mission et lieu). */
export function buildDecisionEmailText(kind: DecisionKind, demande: MessageDemande, ecole: string): string {
  const d = formatDateLongue(demande.date);
  const lines = ["Bonjour,", ""];
  if (kind === "retenu") {
    lines.push(`Merci de votre disponibilité : vous êtes retenu(e) pour le remplacement du ${d}.`, "", "Vos créneaux :");
    lines.push(...sortedCreneaux(demande.creneaux).map((c) => `- ${creneauLine(c)}`));
    if (demande.remplaceLabel?.trim()) lines.push("", `Personne remplacée : ${demande.remplaceLabel.trim()}`);
    if (demande.note?.trim()) lines.push("", `Précisions : ${demande.note.trim()}`);
  } else if (kind === "non_retenu") {
    lines.push(
      `Le remplacement du ${d} est désormais pourvu.`,
      "Nous ne pourrons pas faire appel à vous cette fois-ci. Merci beaucoup pour votre réponse.",
    );
  } else {
    lines.push(`La demande de remplacement du ${d} est annulée. Vous n'avez rien à faire. Merci pour votre réactivité.`);
  }
  lines.push("", "Cordialement,", ecole);
  return lines.join("\n");
}

export function buildDecisionEmailHtml(kind: DecisionKind, demande: MessageDemande, ecole: string): string {
  const d = escapeHtml(formatDateLongue(demande.date));
  let corps: string;
  if (kind === "retenu") {
    const items = sortedCreneaux(demande.creneaux)
      .map((c) => `<li style="margin:4px 0">${escapeHtml(creneauLine(c))}</li>`)
      .join("");
    const remplace = demande.remplaceLabel?.trim()
      ? `<p style="margin:12px 0 0"><strong>Personne remplacée :</strong> ${escapeHtml(demande.remplaceLabel.trim())}</p>`
      : "";
    const note = demande.note?.trim()
      ? `<p style="margin:12px 0 0"><strong>Précisions :</strong> ${escapeHtml(demande.note.trim())}</p>`
      : "";
    corps = `<p>Merci de votre disponibilité : vous êtes <strong>retenu(e)</strong> pour le remplacement du <strong>${d}</strong>.</p>
<p style="margin:12px 0 4px"><strong>Vos créneaux :</strong></p>
<ul style="margin:0;padding-left:20px">${items}</ul>
${remplace}${note}`;
  } else if (kind === "non_retenu") {
    corps = `<p>Le remplacement du <strong>${d}</strong> est désormais pourvu.</p>
<p>Nous ne pourrons pas faire appel à vous cette fois-ci. Merci beaucoup pour votre réponse.</p>`;
  } else {
    corps = `<p>La demande de remplacement du <strong>${d}</strong> est <strong>annulée</strong>. Vous n'avez rien à faire. Merci pour votre réactivité.</p>`;
  }
  return `<div style="font-family:Arial,Helvetica,sans-serif;font-size:15px;color:#1f2937;max-width:560px">
<p>Bonjour,</p>
${corps}
<p>Cordialement,<br>${escapeHtml(ecole)}</p>
</div>`;
}

export function buildDecisionPush(kind: DecisionKind, demande: MessageDemande): { title: string; body: string } {
  const jour = formatJourCourt(demande.date);
  if (kind === "retenu") {
    const plages = sortedCreneaux(demande.creneaux).map(formatPlage).join(", ");
    return { title: "Remplacement confirmé", body: `${jour}${plages ? ` ${plages}` : ""} : vous êtes retenu(e). Merci !` };
  }
  if (kind === "non_retenu") {
    return { title: "Remplacement pourvu", body: `${jour} : le poste est pourvu. Merci pour votre réponse.` };
  }
  return { title: "Remplacement annulé", body: `${jour} : la demande est annulée.` };
}
