import "server-only";
import { isValidSender, maskPhone, normalizeFrenchMobile, smsSegments, toGsmText } from "./gsm";
import { isOvhSmsConfigured, sendOvhSms } from "./ovh";

export type SendSmsResult =
  | { status: "essai"; segments: number; masked: string }
  | { status: "non_configure" }
  | { status: "invalide"; error: string }
  | { status: "envoye"; segments: number; masked: string; ids: number[]; creditsUsed: number }
  | { status: "incertain"; segments: number; masked: string; error: string }
  | { status: "echec"; segments: number; masked: string; error: string };

/**
 * Façade d'envoi. Ne touche pas à la base : l'appelant journalise.
 * mode "essai" : aucun contact avec OVH.
 */
export async function sendSms(p: {
  to: string;
  message: string;
  sender: string;
  mode: "reel" | "essai";
}): Promise<SendSmsResult> {
  const e164 = normalizeFrenchMobile(p.to);
  if (!e164) return { status: "invalide", error: "Numéro mobile invalide" };
  const masked = maskPhone(e164);
  const segments = smsSegments(toGsmText(p.message));
  if (p.mode === "essai") return { status: "essai", segments, masked };
  if (!isValidSender(p.sender)) {
    return { status: "invalide", error: "Expéditeur invalide : 3 à 11 caractères (lettres, chiffres, espace), au moins une lettre" };
  }
  if (!isOvhSmsConfigured()) return { status: "non_configure" };
  const r = await sendOvhSms({ sender: p.sender, receivers: [e164], message: p.message });
  if (!r.ok && r.uncertain) return { status: "incertain", segments, masked, error: r.error };
  if (!r.ok) return { status: "echec", segments, masked, error: r.error };
  if (r.invalidReceivers.length > 0) {
    return { status: "echec", segments, masked, error: "Numéro refusé par OVH" };
  }
  return { status: "envoye", segments, masked, ids: r.ids, creditsUsed: r.creditsUsed };
}
