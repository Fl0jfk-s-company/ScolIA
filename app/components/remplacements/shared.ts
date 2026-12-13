import type { DemandeStatut } from "@/app/lib/remplacements-rules";

export async function api<T = unknown>(url: string, init?: RequestInit): Promise<T> {
  const r = await fetch(url, {
    cache: "no-store",
    ...init,
    headers: { "Content-Type": "application/json", ...(init?.headers || {}) },
  });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error((j as { error?: string }).error || "Une erreur est survenue.");
  return j as T;
}

export type MeInfo = {
  isAdmin: boolean;
  isGestionnaire: boolean;
  smsConfigured: boolean;
  reglages: {
    gestionnaireUserId: string | null;
    gestionnaireNom: string | null;
    smsExpediteur: string;
    smsActif: boolean;
    smsModeEssai: boolean;
  };
};

export type Membre = { userId: string; displayName: string; email: string };

export type DestinataireView = {
  id: string;
  userId: string;
  displayName: string;
  email: string;
  phoneMobile: string | null;
  phoneMasque?: string | null;
  actif: boolean;
};

/* Classes : >= 16 px pour éviter le zoom iOS sur téléphone. */
export const inputCls =
  "w-full rounded-xl border border-slate-300 bg-white px-3 py-2.5 text-base text-slate-900 focus:border-slate-500 focus:outline-none";
export const btnCls =
  "rounded-xl px-4 py-2.5 text-sm font-bold ring-1 ring-slate-300 text-slate-700 hover:bg-slate-50 disabled:opacity-40 disabled:cursor-not-allowed";
export const btnDarkCls =
  "rounded-xl px-4 py-2.5 text-sm font-bold bg-slate-900 text-white hover:bg-slate-800 disabled:opacity-40 disabled:cursor-not-allowed";
export const btnDangerCls =
  "rounded-xl px-4 py-2.5 text-sm font-bold text-rose-700 ring-1 ring-rose-200 hover:bg-rose-50 disabled:opacity-40";
export const cardCls = "rounded-2xl bg-white p-4 ring-1 ring-slate-200";

export function fmtDate(iso: string): string {
  const d = new Date(`${iso}T12:00:00Z`);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", timeZone: "Europe/Paris" });
}

export function fmtHeure(hhmm: string): string {
  const [h, m] = hhmm.split(":");
  return m === "00" ? `${Number(h)}h` : `${Number(h)}h${m}`;
}

export function fmtCreneau(c: { debut: string; fin: string }): string {
  return `${fmtHeure(c.debut)} – ${fmtHeure(c.fin)}`;
}

export function fmtDateTime(iso: string | null): string {
  if (!iso) return "";
  return new Date(iso).toLocaleString("fr-FR", {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    timeZone: "Europe/Paris",
  });
}

export const STATUT_LABEL: Record<DemandeStatut, { text: string; cls: string }> = {
  ouverte: { text: "Ouverte", cls: "bg-emerald-100 text-emerald-800" },
  pourvue: { text: "Pourvue", cls: "bg-sky-100 text-sky-800" },
  annulee: { text: "Annulée", cls: "bg-slate-200 text-slate-700" },
  expiree: { text: "Expirée", cls: "bg-amber-100 text-amber-800" },
};

export type CanalEnvoi = "email" | "sms" | "push";

const ABSENT_TEXT: Record<CanalEnvoi, string> = {
  email: "pas d'adresse e-mail",
  sms: "pas de portable",
  push: "impossible (notifications non activées)",
};

/** Traduit les statuts EXACTS renvoyés par POST /api/remplacements/demandes/[id]/envoyer. */
export function statutEnvoi(raw: unknown, canal: CanalEnvoi): { text: string; tone: "ok" | "warn" | "bad" | "muted" } {
  const v = typeof raw === "string" ? raw : "";
  switch (v) {
    case "envoye":
      return { text: canal === "push" ? "proposée sur ses appareils" : "envoyé", tone: "ok" };
    case "echec":
      return { text: "échec", tone: "bad" };
    case "absent":
      return { text: ABSENT_TEXT[canal], tone: "bad" };
    case "desactive":
      return { text: "non demandé", tone: "muted" };
    case "essai":
      return { text: "mode essai (aucun SMS réel)", tone: "warn" };
    case "non_configure":
      return { text: "SMS non configuré", tone: "muted" };
    case "invalide":
      return { text: "numéro ou expéditeur invalide", tone: "bad" };
    case "incertain":
      return { text: "incertain : peut-être parti, ne pas renvoyer", tone: "warn" };
    default:
      return { text: v || "—", tone: "muted" };
  }
}

export const TONE_CLS = {
  ok: "text-emerald-700",
  warn: "text-amber-700",
  bad: "text-rose-700",
  muted: "text-slate-500",
} as const;
