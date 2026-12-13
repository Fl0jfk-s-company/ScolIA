/**
 * Utilitaires SMS purs (aucune dépendance serveur) : alphabet GSM 03.38,
 * décompte de segments, normalisation des mobiles, masquage.
 */

// Table de base GSM 03.38 (un septet par caractère). « ç » minuscule n'y figure
// pas (seul « Ç » y est) : ç est donc converti en c.
const GSM_BASIC =
  "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡" +
  "ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";
// Extension (échappement ESC + septet : compte pour 2).
const GSM_EXT = "\f^{}\\[~]|€";

const BASIC_SET = new Set(Array.from(GSM_BASIC));
const EXT_SET = new Set(Array.from(GSM_EXT));

const REPLACEMENTS: Record<string, string> = {
  "’": "'", "‘": "'", "‚": "'", "′": "'", "`": "'", "´": "'",
  "“": '"', "”": '"', "„": '"', "«": '"', "»": '"', "″": '"',
  "–": "-", "—": "-", "‑": "-", "‒": "-", "−": "-",
  " ": " ", " ": " ", " ": " ", " ": " ", " ": " ", "​": "",
  "…": "...", "œ": "oe", "Œ": "OE", "ç": "c", "•": "-", "·": "-",
  "©": "(c)", "®": "(R)", "™": "TM", "×": "x", "÷": "/", "°": "o", "\t": " ",
  "À": "A", "È": "E", "Ù": "U", "Ì": "I", "Ò": "O",
  "Â": "A", "Ê": "E", "Î": "I", "Ô": "O", "Û": "U", "Ë": "E", "Ï": "I", "Ÿ": "Y",
  "â": "a", "ê": "e", "î": "i", "ô": "o", "û": "u", "ë": "e", "ï": "i", "ÿ": "y",
};

function isGsmChar(ch: string): boolean {
  return BASIC_SET.has(ch) || EXT_SET.has(ch);
}

/** Convertit un texte vers l'alphabet GSM 7 bits (base + extension). */
export function toGsmText(text: string): string {
  let out = "";
  for (const ch of Array.from(text.normalize("NFC"))) {
    if (isGsmChar(ch)) {
      out += ch;
      continue;
    }
    const rep = REPLACEMENTS[ch];
    if (rep !== undefined) {
      out += rep;
      continue;
    }
    // Repli : retirer les diacritiques (NFD), sinon « ? ».
    const base = ch.normalize("NFD").replace(/[̀-ͯ]/g, "");
    if (base && Array.from(base).every(isGsmChar)) out += base;
    else if (/\p{Cc}|\p{Cf}/u.test(ch)) out += "";
    else out += "?";
  }
  return out;
}

/** Nombre de SMS facturés pour ce texte tel quel (sans conversion préalable). */
export function smsSegments(text: string): number {
  const chars = Array.from(text);
  if (chars.length === 0) return 0;
  if (chars.every(isGsmChar)) {
    const units = chars.reduce((n, c) => n + (EXT_SET.has(c) ? 2 : 1), 0);
    if (units <= 160) return 1;
    return Math.ceil(units / 153);
  }
  // UCS-2 : les caractères hors BMP pèsent 2 unités UTF-16.
  const units = text.length;
  if (units <= 70) return 1;
  return Math.ceil(units / 67);
}

const DOM_PREFIXES = ["262", "590", "594", "596", "269"];

/** Normalise un mobile français (ou DOM en E.164) en `+33XXXXXXXXX`, sinon null. */
export function normalizeFrenchMobile(raw: string): string | null {
  if (typeof raw !== "string") return null;
  let s = raw.trim();
  if (!/^[+\d\s.\-()]+$/.test(s)) return null;
  const hadPlus = s.startsWith("+");
  s = s.replace(/[\s.\-()]/g, "");
  if (hadPlus) s = s.slice(1);
  else if (s.startsWith("00")) s = s.slice(2);
  else if (/^0\d{9}$/.test(s)) s = "33" + s.slice(1);
  else return null;
  if (!/^\d+$/.test(s)) return null;
  if (s.startsWith("33")) {
    // « +33 (0)6 … » : zéro de tronc tolérable
    let rest = s.slice(2);
    if (rest.length === 10 && rest.startsWith("0")) rest = rest.slice(1);
    return /^[67]\d{8}$/.test(rest) ? "+33" + rest : null;
  }
  for (const p of DOM_PREFIXES) {
    if (s.startsWith(p) && /^\d{9}$/.test(s.slice(p.length)) && s[p.length] !== "0") {
      return "+" + s;
    }
  }
  return null;
}

/** Masque un numéro E.164 : `+33612345678` -> `06••••••78`. */
export function maskPhone(e164: string): string {
  const m = /^\+33(\d{9})$/.exec(e164);
  if (m) {
    const n = "0" + m[1];
    return n.slice(0, 2) + "••••••" + n.slice(-2);
  }
  const digits = e164.replace(/\D/g, "");
  if (digits.length < 6) return "••••";
  return "+" + digits.slice(0, 3) + "••••••" + digits.slice(-2);
}

/** Expéditeur SMS alphanumérique : 3 à 11 caractères (lettres, chiffres, espace), au moins une lettre. */
export function isValidSender(s: string): boolean {
  return /^[A-Za-z0-9 ]{3,11}$/.test(s) && /[A-Za-z]/.test(s);
}
