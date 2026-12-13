import "server-only";

import { randomBytes, randomUUID } from "crypto";
import {
  findActiveBookingByGoogleEvent,
  getRdvInscriptionConfig,
  getRdvInscriptionDirectionBySlug,
  insertRdvInscriptionBooking,
  listExpiredPendingBookings,
  listActiveBookingsForEleve,
  markRdvInscriptionBookingCancelled,
  markRdvInscriptionBookingCancelledForReschedule,
  markRdvInscriptionBookingConfirmed,
  markRdvInscriptionBookingExpired,
  findBookingByConfirmToken,
  findBookingByReconfirmToken,
  findBookingByRescheduleToken,
  findRdvInscriptionBookingById,
  markRdvInscriptionReconfirm,
  listBookingsDueForReconfirmMail,
  markRdvInscriptionReconfirmMailSent,
  refreshRdvInscriptionRescheduleToken,
  updateRdvInscriptionBookingSlot,
} from "@/app/lib/rdv-inscription-db";
import {
  confirmInscriptionCalendarEvent,
  holdInscriptionCalendarEvent,
  listAvailableInscriptionSlots,
  releaseInscriptionCalendarHold,
  restoreInscriptionCalendarSlot,
  markParentReconfirmedOnCalendar,
  cancelConfirmedInscriptionEvent,
  retireInscriptionCalendarSlot,
} from "@/app/lib/rdv-inscription-gcal";
import {
  sendRdvInscriptionConfirmationMails,
  sendRdvInscriptionReconfirmMail,
  sendRdvInscriptionCreatedPreinscritNotify,
  sendRdvInscriptionRescheduleRequestMail,
  sendRdvInscriptionSlotChangedByAdminMail,
} from "@/app/lib/rdv-inscription-mail";
import {
  RDV_EMAIL_GATE_TTL_MS,
} from "@/app/lib/rdv-inscription-email-gate";
import { normalizeParentEmail } from "@/app/lib/eleves-parent-emails";
import {
  assertEleveAllowedForRdvParent,
  assertEleveStillMatchesRdvBooking,
  createPreinscritFromRdvBooking,
  searchRdvInscriptionByIdentity,
  searchRdvInscriptionMatchCandidates,
} from "@/app/lib/rdv-inscription-eleve";
import { normalizeEleveDateNaissance } from "@/app/lib/eleves-config";
import {
  getInscriptionLevelMeta,
  isInscriptionLevelId,
  inscriptionLevelsForDirectionSlug,
} from "@/app/lib/document-templates/inscription-levels";
import { resolveCurrentEtablissementId } from "@/app/lib/ent-core-db";
import { parseManualRdvSlot } from "@/app/lib/rdv-inscription-manual-slot";
import { shouldReleaseFreedSlot } from "@/app/lib/rdv-inscription-gcal-props";
import { tenantAbsolutePath } from "@/app/lib/tenant-context";
import type {
  RdvInscriptionBookInput,
  RdvInscriptionBookingRow,
  RdvInscriptionSlot,
} from "@/app/lib/rdv-inscription-types";
import { isValidDirectionSlug } from "@/app/lib/rdv-inscription-types";
import {
  DEFAULT_RDV_INSCRIPTION_TITLE,
  RDV_BOOK_CONFIRM_PHRASE,
  splitRdvTitlePatterns,
} from "@/app/lib/rdv-inscription-types";
import type { RdvMatchCandidate } from "@/app/lib/rdv-inscription-match";
import { isValidParentEmail } from "@/app/lib/eleves-parent-emails";

/** Délai de filet pour un hold pending non finalisé (échec technique). */
export const RDV_CONFIRM_TTL_MS = 2 * 60 * 60 * 1000;

async function releaseExpiredPendings(etablissementId?: string): Promise<void> {
  const expired = await listExpiredPendingBookings({ etablissementId, limit: 40 });
  for (const b of expired) {
    try {
      await releaseInscriptionCalendarHold({
        calendarId: b.googleCalendarId,
        eventId: b.googleEventId,
        bookingId: b.id,
      });
    } catch (e) {
      // Créneau resté masqué : réparable via « Créneaux masqués » dans le paramétrage.
      console.error("[rdv-inscription] release hold expiré:", { eventId: b.googleEventId }, e);
    }
    await markRdvInscriptionBookingExpired({
      bookingId: b.id,
      etablissementId: b.etablissementId,
    });
  }
}

function directionPageSettings(direction: {
  title: string;
  intro: string;
  eventTitlePattern: string;
  notifyEmail: string | null;
  location: string;
  consentLabel: string;
  horizonDays: number;
}) {
  return {
    title: direction.title,
    intro: direction.intro,
    eventTitlePattern: direction.eventTitlePattern,
    notifyEmail: direction.notifyEmail,
    location: direction.location,
    consentLabel: direction.consentLabel,
    horizonDays: direction.horizonDays,
  };
}

export async function listPublicSlotsForDirection(slug: string): Promise<{
  ok: true;
  configTitle: string;
  intro: string;
  consentLabel: string;
  location: string;
  directionLabel: string;
  directriceDisplayName: string | null;
  levels: Array<{ id: string; label: string }>;
  slots: RdvInscriptionSlot[];
} | { ok: false; status: number; error: string }> {
  try {
    const config = await getRdvInscriptionConfig();
    const direction = await getRdvInscriptionDirectionBySlug(slug, { activeOnly: true });
    if (!direction) {
      return { ok: false, status: 404, error: "Direction introuvable." };
    }
    if (!config.googleLinked) {
      return {
        ok: false,
        status: 503,
        error: "Agenda non connecté — contactez l’établissement.",
      };
    }
    if (!direction.googleCalendarId.trim()) {
      return {
        ok: false,
        status: 503,
        error: "Agenda de cette direction non configuré.",
      };
    }

    const levels = inscriptionLevelsForDirectionSlug(slug).map((l) => ({
      id: l.id,
      label: l.label,
    }));

    await releaseExpiredPendings();
    const slots = await listAvailableInscriptionSlots({
      calendarId: direction.googleCalendarId,
      titlePattern: direction.eventTitlePattern,
      horizonDays: direction.horizonDays,
    });
    return {
      ok: true,
      configTitle: direction.title,
      intro: direction.intro,
      consentLabel: direction.consentLabel,
      location: direction.location,
      directionLabel: direction.label,
      directriceDisplayName: direction.directriceDisplayName,
      levels,
      slots,
    };
  } catch (e) {
    const raw = e instanceof Error ? e.message : String(e);
    const isGoogleNetwork =
      /fetch failed|ECONNRESET|ETIMEDOUT|ENOTFOUND|EAI_AGAIN|network|UND_ERR|inaccessible \(réseau\)/i.test(
        raw,
      );
    const isDbNetwork =
      /CONNECT_TIMEOUT|injoignable|Base de données|too many clients|53300/i.test(raw);
    return {
      ok: false,
      status: 502,
      error: isDbNetwork
        ? raw.includes("Base de données")
          ? raw
          : "Base de données injoignable (délai dépassé). Réessayez dans un instant."
        : isGoogleNetwork
          ? "Impossible de joindre Google Agenda (réseau). Réessayez dans un instant, ou reconnectez Google dans le paramétrage RDV."
          : raw || "Impossible de lire Google Agenda.",
    };
  }
}

export async function matchPublicRdvInscription(opts: {
  slug: string;
  parentEmail: string;
  parentPhone?: string;
  studentFirstName: string;
  studentLastName: string;
  /** Obligatoire pour le matching identité (foyers séparés). */
  dateNaissance: string;
}): Promise<
  | {
      ok: true;
      candidates: RdvMatchCandidate[];
      homeEtablissement: { codeRne: string; label: string; adresse: string | null } | null;
      mode: "contact" | "identity";
    }
  | { ok: false; status: number; error: string }
> {
  const direction = await getRdvInscriptionDirectionBySlug(opts.slug, { activeOnly: true });
  if (!direction) {
    return { ok: false, status: 404, error: "Direction introuvable." };
  }
  const parentEmail = opts.parentEmail.trim().toLowerCase();
  if (!isValidParentEmail(parentEmail)) {
    return { ok: false, status: 400, error: "E-mail parent requis et valide." };
  }
  const studentFirstName = opts.studentFirstName.trim();
  const studentLastName = opts.studentLastName.trim();
  if (!studentFirstName && !studentLastName) {
    return {
      ok: false,
      status: 400,
      error: "Indiquez au moins le nom ou le prénom de l’élève (comme sur École Directe).",
    };
  }
  const dateNaissance = normalizeEleveDateNaissance(opts.dateNaissance);
  if (!dateNaissance) {
    return {
      ok: false,
      status: 400,
      error: "Date de naissance de l’élève requise (JJ/MM/AAAA).",
    };
  }

  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) {
    return { ok: false, status: 503, error: "Établissement introuvable." };
  }

  const { getHomeEtablissementForRdv } = await import("@/app/lib/rdv-inscription-eleve");
  const homeEtablissement = await getHomeEtablissementForRdv(etabId);

  // 1) Si l’e-mail est déjà connu sur un foyer : matching contact + nom (pas d’identité globale).
  const byContact = await searchRdvInscriptionMatchCandidates({
    etablissementId: etabId,
    parentEmail,
    parentPhone: opts.parentPhone,
    studentFirstName,
    studentLastName,
  });
  if (byContact.length) {
    return { ok: true, candidates: byContact, homeEtablissement, mode: "contact" };
  }

  // 2) E-mail non reconnu : identité (naissance + nom OU prénom), jamais de création de dossier.
  const byIdentity = await searchRdvInscriptionByIdentity({
    etablissementId: etabId,
    studentFirstName,
    studentLastName,
    dateNaissance,
  });
  return { ok: true, candidates: byIdentity, homeEtablissement, mode: "identity" };
}

export function normalizeRdvBookConfirmPhrase(value: string): string {
  return value
    .trim()
    .toUpperCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "");
}

export function isValidRdvBookConfirmPhrase(value: string | undefined | null): boolean {
  return normalizeRdvBookConfirmPhrase(value || "") === RDV_BOOK_CONFIRM_PHRASE;
}

/**
 * Ligne « Fratrie chez nous : … » pour l'agenda direction (personnel seulement).
 * Ne bloque jamais la réservation : en cas d'erreur, pas de ligne.
 */
async function rdvFratrieLine(opts: {
  etablissementId: string;
  eleveId: string | null;
  parentEmail: string;
}): Promise<string> {
  try {
    const { listFratrieSiblings } = await import("@/app/lib/foyer-fratrie");
    const { formatFratrieAgendaLine } = await import("@/app/lib/foyer-fratrie-format");
    const siblings = await listFratrieSiblings({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
      parentEmails: [opts.parentEmail],
    });
    return formatFratrieAgendaLine(siblings);
  } catch (e) {
    const code = (e as { code?: unknown } | null)?.code;
    console.warn("[rdv-inscription] fratrie:", typeof code === "string" ? code : e instanceof Error ? e.name : "error");
    return "";
  }
}

function restoreTitleForDirection(eventTitlePattern: string): string {
  const first = splitRdvTitlePatterns(eventTitlePattern)[0]?.trim();
  return first || DEFAULT_RDV_INSCRIPTION_TITLE;
}

function formatParisStamp(d: Date): string {
  return d.toLocaleString("fr-FR", {
    timeZone: "Europe/Paris",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/**
 * Créneau d’un RDV confirmé que la famille abandonne (annulation J-7, changement de créneau).
 * Assez loin du RDV (≥ délai de la direction) : remis libre, avec une ligne de trace.
 * Trop proche : retiré (« ANNULÉ ») pour que la direction le voie dans son agenda.
 */
async function freeSlotAfterFamilyChange(opts: {
  booking: RdvInscriptionBookingRow;
  titlePattern: string;
  releaseMinHours: number;
  reason: string;
}): Promise<{ ok: true; released: boolean } | { ok: false; message: string }> {
  const b = opts.booking;
  const now = new Date();
  const studentLabel = `${b.studentLastName.trim().toUpperCase()} ${b.studentFirstName.trim()}`.trim();
  if (shouldReleaseFreedSlot({ startAt: b.startAt, releaseMinHours: opts.releaseMinHours, now })) {
    const restored = await restoreInscriptionCalendarSlot({
      calendarId: b.googleCalendarId,
      eventId: b.googleEventId,
      bookingId: b.id,
      restoreTitle: restoreTitleForDirection(opts.titlePattern),
      traceLine: `Créneau libéré le ${formatParisStamp(now)} — ${opts.reason} (${studentLabel}).`,
    });
    return restored.ok ? { ok: true, released: true } : restored;
  }
  const retired = await retireInscriptionCalendarSlot({
    calendarId: b.googleCalendarId,
    eventId: b.googleEventId,
    bookingId: b.id,
    reasonLine: `${opts.reason} le ${formatParisStamp(now)}, moins de ${opts.releaseMinHours} h avant le RDV : créneau non remis en ligne.`,
  });
  return retired.ok ? { ok: true, released: false } : retired;
}

/**
 * Libère les RDV actifs du même élève (même direction) pour permettre un changement de créneau.
 * Ancien créneau confirmé : remis libre ou retiré selon le délai de la direction.
 */
async function supersedeActiveBookingsForEleve(opts: {
  eleveId: string;
  directionSlug: string;
  etablissementId: string;
  titlePattern: string;
  releaseMinHours: number;
  keepEventId?: string | null;
}): Promise<{ supersededIds: string[]; warnings: string[] }> {
  const active = await listActiveBookingsForEleve({
    eleveId: opts.eleveId,
    directionSlug: opts.directionSlug,
    etablissementId: opts.etablissementId,
  });
  const supersededIds: string[] = [];
  const warnings: string[] = [];
  const keepEventId = opts.keepEventId?.trim() || "";

  for (const prev of active) {
    if (keepEventId && prev.googleEventId === keepEventId) {
      continue;
    }
    try {
      if (prev.status === "pending") {
        // Même règle que pour un confirmé : un échec Google n'empêche pas d'annuler en base
        // (sinon l'élève garderait deux RDV actifs). Le créneau reste réparable depuis l'admin.
        try {
          await releaseInscriptionCalendarHold({
            calendarId: prev.googleCalendarId,
            eventId: prev.googleEventId,
            bookingId: prev.id,
          });
        } catch (e) {
          warnings.push(`${prev.id}: ${e instanceof Error ? e.message : String(e)}`);
        }
      } else if (prev.status === "confirmed") {
        try {
          const freed = await freeSlotAfterFamilyChange({
            booking: prev,
            titlePattern: opts.titlePattern,
            releaseMinHours: opts.releaseMinHours,
            reason: "Changement de créneau par la famille",
          });
          if (!freed.ok) {
            warnings.push(`${prev.id}: ${freed.message}`);
          }
        } catch (e) {
          warnings.push(`${prev.id}: ${e instanceof Error ? e.message : String(e)}`);
        }
      }
      await markRdvInscriptionBookingCancelled({
        bookingId: prev.id,
        etablissementId: opts.etablissementId,
      });
      supersededIds.push(prev.id);
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      warnings.push(`${prev.id}: ${msg}`);
      console.error("[rdv-inscription] supersede:", e);
    }
  }

  return { supersededIds, warnings };
}

/** RDV actifs déjà pris pour cet élève (affichage public). */
export async function getActiveRdvBookingsForEleve(opts: {
  directionSlug: string;
  eleveId: string;
  parentEmail: string;
}): Promise<
  | { ok: true; bookings: RdvInscriptionBookingRow[] }
  | { ok: false; status: number; error: string }
> {
  const slug = opts.directionSlug.trim().toLowerCase();
  const eleveId = opts.eleveId.trim();
  const parentEmail = opts.parentEmail.trim().toLowerCase();
  if (!slug || !eleveId || !parentEmail) {
    return { ok: false, status: 400, error: "Paramètres manquants." };
  }
  if (!isValidParentEmail(parentEmail)) {
    return { ok: false, status: 400, error: "E-mail invalide." };
  }

  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) {
    return { ok: false, status: 503, error: "Établissement introuvable." };
  }

  const active = await listActiveBookingsForEleve({
    eleveId,
    directionSlug: slug,
    etablissementId: etabId,
  });
  const bookings = active.filter((b) => b.parentEmail === parentEmail);
  if (active.length > 0 && bookings.length === 0) {
    return { ok: false, status: 403, error: "Élève non rattaché à ces coordonnées parent." };
  }
  return { ok: true, bookings };
}

/** @deprecated Utiliser getActiveRdvBookingsForEleve */
export async function getActiveRdvBookingForEleve(opts: {
  directionSlug: string;
  eleveId: string;
  parentEmail: string;
}): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow | null }
  | { ok: false; status: number; error: string }
> {
  const result = await getActiveRdvBookingsForEleve(opts);
  if (!result.ok) return result;
  return { ok: true, booking: result.bookings[0] || null };
}

/**
 * Suppression admin : libère le créneau Google, annule en BDD, mail parent
 * avec rappel des RDV encore actifs.
 */
export async function cancelRdvInscriptionBookingAsAdmin(bookingId: string): Promise<
  | {
      ok: true;
      booking: RdvInscriptionBookingRow;
      remaining: RdvInscriptionBookingRow[];
      mailWarning?: string;
    }
  | { ok: false; status: number; error: string }
> {
  const found = await findRdvInscriptionBookingById({ bookingId });
  if (!found) {
    return { ok: false, status: 404, error: "Réservation introuvable." };
  }
  if (found.status !== "pending" && found.status !== "confirmed") {
    return {
      ok: false,
      status: 400,
      error: "Cette réservation n’est plus active (déjà annulée ou expirée).",
    };
  }

  const direction = await getRdvInscriptionDirectionBySlug(found.directionSlug, {
    etablissementId: found.etablissementId,
  });
  if (!direction) {
    return { ok: false, status: 404, error: "Direction introuvable." };
  }

  const restoreTitle = restoreTitleForDirection(direction.eventTitlePattern);
  try {
    if (found.status === "pending") {
      await releaseInscriptionCalendarHold({
        calendarId: found.googleCalendarId,
        eventId: found.googleEventId,
        bookingId: found.id,
      });
    } else {
      const restored = await restoreInscriptionCalendarSlot({
        calendarId: found.googleCalendarId,
        eventId: found.googleEventId,
        bookingId: found.id,
        restoreTitle,
      });
      if (!restored.ok) {
        return { ok: false, status: 502, error: restored.message };
      }
    }
  } catch (e) {
    return {
      ok: false,
      status: 502,
      error: e instanceof Error ? e.message : String(e),
    };
  }

  const cancelled = await markRdvInscriptionBookingCancelled({
    bookingId: found.id,
    etablissementId: found.etablissementId,
  });
  if (!cancelled) {
    return { ok: false, status: 500, error: "Annulation impossible en base." };
  }

  let remaining: RdvInscriptionBookingRow[] = [];
  if (found.eleveId) {
    const allActive = await listActiveBookingsForEleve({
      eleveId: found.eleveId,
      etablissementId: found.etablissementId,
    });
    remaining = allActive.filter(
      (b) => b.id !== found.id && b.parentEmail === found.parentEmail,
    );
  }

  const remainingDirectionLabels: Record<string, string> = {};
  for (const b of remaining) {
    if (remainingDirectionLabels[b.directionSlug]) continue;
    const d = await getRdvInscriptionDirectionBySlug(b.directionSlug, {
      etablissementId: found.etablissementId,
    });
    remainingDirectionLabels[b.directionSlug] = d?.label || b.directionSlug;
  }

  const { sendRdvInscriptionCancelledByAdminMail } = await import(
    "@/app/lib/rdv-inscription-mail"
  );
  const mail = await sendRdvInscriptionCancelledByAdminMail({
    page: directionPageSettings(direction),
    cancelled,
    directionLabel: direction.label,
    remaining,
    remainingDirectionLabels,
  });

  return {
    ok: true,
    booking: cancelled,
    remaining,
    mailWarning: mail.error,
  };
}

const RDV_RESCHEDULE_TOKEN_TTL_MS = 14 * 24 * 60 * 60 * 1000;

/**
 * Admin : retire le créneau (plus libre), annule la réservation, mail d’excuse + lien rechoix.
 */
export async function requestRdvInscriptionRescheduleAsAdmin(opts: {
  bookingId: string;
  note?: string | null;
}): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; mailWarning?: string }
  | { ok: false; status: number; error: string }
> {
  const found = await findRdvInscriptionBookingById({ bookingId: opts.bookingId });
  if (!found) {
    return { ok: false, status: 404, error: "Réservation introuvable." };
  }
  if (found.status !== "pending" && found.status !== "confirmed") {
    return {
      ok: false,
      status: 400,
      error: "Cette réservation n’est plus active (déjà annulée ou expirée).",
    };
  }

  const direction = await getRdvInscriptionDirectionBySlug(found.directionSlug, {
    etablissementId: found.etablissementId,
  });
  if (!direction) {
    return { ok: false, status: 404, error: "Direction introuvable." };
  }

  const note = String(opts.note || "").trim().slice(0, 1000) || null;

  try {
    const retired = await retireInscriptionCalendarSlot({
      calendarId: found.googleCalendarId,
      eventId: found.googleEventId,
      bookingId: found.id,
      reasonLine: note
        ? `Retiré par l’établissement (demande de rechoix). ${note}`
        : "Retiré par l’établissement (demande de rechoix — direction indisponible).",
    });
    if (!retired.ok) {
      return { ok: false, status: 502, error: retired.message };
    }
  } catch (e) {
    return {
      ok: false,
      status: 502,
      error: e instanceof Error ? e.message : String(e),
    };
  }

  const rescheduleToken = randomBytes(32).toString("hex");
  const rescheduleTokenExpiresAt = new Date(Date.now() + RDV_RESCHEDULE_TOKEN_TTL_MS);

  const cancelled = await markRdvInscriptionBookingCancelledForReschedule({
    bookingId: found.id,
    etablissementId: found.etablissementId,
    adminCancelNote: note,
    rescheduleToken,
    rescheduleTokenExpiresAt,
  });
  if (!cancelled) {
    return { ok: false, status: 500, error: "Annulation impossible en base." };
  }

  // Inclure la direction dans l’URL : fallback d’erreur correct + lecture parent claire.
  // Consommation via Route Handler (pose du cookie gate — impossible en Server Component).
  const rebookParams = new URLSearchParams({
    token: rescheduleToken,
    direction: cancelled.directionSlug,
  });
  const rebookUrl = await tenantAbsolutePath(
    `/api/rdv-inscription/rebook?${rebookParams.toString()}`,
  );
  const mail = await sendRdvInscriptionRescheduleRequestMail({
    page: directionPageSettings(direction),
    booking: cancelled,
    directionLabel: direction.label,
    rebookUrl,
    adminNote: note,
  });

  return {
    ok: true,
    booking: cancelled,
    mailWarning: mail.error,
  };
}

/**
 * Renvoie le mail de rechoix (bon lien direction) pour un RDV déjà annulé
 * avec demande d’autre créneau. Renouvelle le token (TTL 14 j).
 */
export async function resendRdvInscriptionRescheduleMailAsAdmin(opts: {
  bookingId: string;
  note?: string | null;
}): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; mailWarning?: string }
  | { ok: false; status: number; error: string }
> {
  const found = await findRdvInscriptionBookingById({ bookingId: opts.bookingId });
  if (!found) {
    return { ok: false, status: 404, error: "Réservation introuvable." };
  }
  if (found.status !== "cancelled" || !found.rescheduleLinkAvailable) {
    return {
      ok: false,
      status: 400,
      error:
        "Renvoi possible uniquement pour un RDV annulé avec demande de rechoix (pas une simple suppression).",
    };
  }

  const direction = await getRdvInscriptionDirectionBySlug(found.directionSlug, {
    etablissementId: found.etablissementId,
  });
  if (!direction) {
    return { ok: false, status: 404, error: "Direction introuvable." };
  }

  const noteRaw = opts.note !== undefined ? String(opts.note || "").trim().slice(0, 1000) : null;
  const note =
    opts.note !== undefined ? noteRaw || null : found.adminCancelNote;

  const rescheduleToken = randomBytes(32).toString("hex");
  const rescheduleTokenExpiresAt = new Date(Date.now() + RDV_RESCHEDULE_TOKEN_TTL_MS);

  const refreshed = await refreshRdvInscriptionRescheduleToken({
    bookingId: found.id,
    etablissementId: found.etablissementId,
    rescheduleToken,
    rescheduleTokenExpiresAt,
    adminCancelNote: opts.note !== undefined ? note : undefined,
  });
  if (!refreshed) {
    return {
      ok: false,
      status: 500,
      error: "Impossible de renouveler le lien de rechoix.",
    };
  }

  const rebookParams = new URLSearchParams({
    token: refreshed.rescheduleToken,
    direction: refreshed.directionSlug,
  });
  const rebookUrl = await tenantAbsolutePath(
    `/api/rdv-inscription/rebook?${rebookParams.toString()}`,
  );
  const mail = await sendRdvInscriptionRescheduleRequestMail({
    page: directionPageSettings(direction),
    booking: refreshed,
    directionLabel: direction.label,
    rebookUrl,
    adminNote: refreshed.adminCancelNote,
  });

  return {
    ok: true,
    booking: refreshed,
    mailWarning: mail.error,
  };
}

/**
 * Admin : change le créneau d’une réservation (après appel téléphone, etc.).
 * Accepte aussi un RDV déjà annulé (ex. après « Demander un autre créneau ») :
 * on réactive en confirmé, on invalide le lien de rechoix parent, mail + ICS.
 * - googleMode `update` : sur un RDV actif, remet l’ancien créneau libre et réserve le nouveau.
 *   Sur un RDV annulé, l’ancien événement a déjà été géré (retiré / libéré) — on ne le touche pas.
 * - googleMode `already_done` : ne touche pas à l’ancien événement Google (déjà géré à la main).
 * Dans les deux cas : maj BDD + mail parent avec ICS.
 */
export async function changeRdvInscriptionSlotAsAdmin(opts: {
  bookingId: string;
  /** Nouvel eventId Google, ou l’actuel pour resynchroniser / réactiver. */
  newEventId: string;
  googleMode: "update" | "already_done";
  note?: string | null;
}): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; mailWarning?: string }
  | { ok: false; status: number; error: string }
> {
  const found = await findRdvInscriptionBookingById({ bookingId: opts.bookingId });
  if (!found) {
    return { ok: false, status: 404, error: "Réservation introuvable." };
  }
  if (
    found.status !== "pending" &&
    found.status !== "confirmed" &&
    found.status !== "cancelled"
  ) {
    return {
      ok: false,
      status: 400,
      error: "Cette réservation ne peut plus être modifiée (expirée).",
    };
  }

  const newEventId = opts.newEventId.trim();
  if (!newEventId) {
    return { ok: false, status: 400, error: "Créneau cible requis." };
  }
  if (opts.googleMode !== "update" && opts.googleMode !== "already_done") {
    return { ok: false, status: 400, error: "Mode Google invalide." };
  }

  const direction = await getRdvInscriptionDirectionBySlug(found.directionSlug, {
    etablissementId: found.etablissementId,
  });
  if (!direction) {
    return { ok: false, status: 404, error: "Direction introuvable." };
  }

  const previousStartAt = found.startAt;
  const previousEndAt = found.endAt;
  const sameEvent = newEventId === found.googleEventId;
  const wasCancelled = found.status === "cancelled";
  const note = String(opts.note || "").trim().slice(0, 1000) || null;

  if (!sameEvent) {
    const taken = await findActiveBookingByGoogleEvent({
      calendarId: found.googleCalendarId,
      eventId: newEventId,
    });
    if (taken && taken.id !== found.id) {
      return {
        ok: false,
        status: 409,
        error: "Ce créneau est déjà réservé par une autre famille.",
      };
    }
  }

  const dossierInscriptionUrl = found.eleveId
    ? await tenantAbsolutePath(
        `/eleves/dossier/${encodeURIComponent(found.eleveId)}/inscription`,
      )
    : null;

  // Ancien créneau Google : libérer seulement si le RDV est encore actif, qu’on gère Google
  // et qu’on change d’événement. Sur un annulé (rechoix / suppression), l’agenda est déjà traité.
  if (!sameEvent && opts.googleMode === "update" && !wasCancelled) {
    const restoreTitle = restoreTitleForDirection(direction.eventTitlePattern);
    try {
      if (found.status === "pending") {
        await releaseInscriptionCalendarHold({
          calendarId: found.googleCalendarId,
          eventId: found.googleEventId,
          bookingId: found.id,
        });
      } else {
        const restored = await restoreInscriptionCalendarSlot({
          calendarId: found.googleCalendarId,
          eventId: found.googleEventId,
          bookingId: found.id,
          restoreTitle,
        });
        if (!restored.ok) {
          return { ok: false, status: 502, error: restored.message };
        }
      }
    } catch (e) {
      return {
        ok: false,
        status: 502,
        error: e instanceof Error ? e.message : String(e),
      };
    }
  }

  const fratrieLine = await rdvFratrieLine({
    etablissementId: found.etablissementId,
    eleveId: found.eleveId,
    parentEmail: found.parentEmail,
  });

  const gcal = await confirmInscriptionCalendarEvent({
    fratrieLine,
    calendarId: found.googleCalendarId,
    eventId: newEventId,
    bookingId: found.id,
    studentFirstName: found.studentFirstName,
    studentLastName: found.studentLastName,
    parentEmail: found.parentEmail,
    parentPhone: found.parentPhone,
    parentFirstName: found.parentFirstName,
    parentLastName: found.parentLastName,
    rdvAttendee: found.rdvAttendee,
    niveauLabel: found.niveauLabel,
    regime: found.regime,
    dossierInscriptionUrl,
    hasPap: found.hasPap,
    papBringToRdv: found.papBringToRdv,
    papUploaded: Boolean(found.papS3Key),
    etablissementOrigineLabel: found.etablissementOrigineLabel,
  });

  if (!gcal.ok) {
    if (!sameEvent && opts.googleMode === "update" && found.status === "confirmed") {
      try {
        await confirmInscriptionCalendarEvent({
          fratrieLine,
          calendarId: found.googleCalendarId,
          eventId: found.googleEventId,
          bookingId: found.id,
          studentFirstName: found.studentFirstName,
          studentLastName: found.studentLastName,
          parentEmail: found.parentEmail,
          parentPhone: found.parentPhone,
          parentFirstName: found.parentFirstName,
          parentLastName: found.parentLastName,
          rdvAttendee: found.rdvAttendee,
          niveauLabel: found.niveauLabel,
          regime: found.regime,
          dossierInscriptionUrl,
          hasPap: found.hasPap,
          papBringToRdv: found.papBringToRdv,
          papUploaded: Boolean(found.papS3Key),
          etablissementOrigineLabel: found.etablissementOrigineLabel,
        });
      } catch (rollbackErr) {
        console.error("[rdv-inscription] change-slot rollback:", rollbackErr);
      }
    }
    const status =
      gcal.reason === "already_booked"
        ? 409
        : gcal.reason === "not_found" || gcal.reason === "past" || gcal.reason === "title_mismatch"
          ? 410
          : 502;
    return { ok: false, status, error: gcal.message };
  }

  if (
    !wasCancelled &&
    previousStartAt === gcal.startAt &&
    previousEndAt === gcal.endAt &&
    sameEvent
  ) {
    return {
      ok: false,
      status: 400,
      error:
        "Les horaires Google sont identiques à ceux déjà enregistrés. Déplacez l’événement dans Agenda, ou choisissez un autre créneau libre.",
    };
  }

  const updated = await updateRdvInscriptionBookingSlot({
    bookingId: found.id,
    etablissementId: found.etablissementId,
    googleEventId: newEventId,
    googleHtmlLink: gcal.htmlLink,
    startAt: new Date(gcal.startAt),
    endAt: new Date(gcal.endAt),
    forceConfirmed: true,
  });
  if (!updated) {
    return { ok: false, status: 500, error: "Mise à jour impossible en base." };
  }

  const mail = await sendRdvInscriptionSlotChangedByAdminMail({
    page: directionPageSettings(direction),
    booking: updated,
    previousStartAt,
    previousEndAt,
    directionLabel: direction.label,
    directriceName: direction.directriceDisplayName,
    adminNote: note,
  });

  return {
    ok: true,
    booking: updated,
    mailWarning: mail.error,
  };
}

/**
 * Admin : fixe à la main la date et l’heure d’un RDV déjà déplacé dans Google Agenda.
 * Ne touche pas à Google (l’événement a été géré à la main). Maj BDD + mail parent avec ICS.
 * Accepte aussi un RDV annulé (rechoix) : on le réactive en confirmé.
 */
export async function setRdvInscriptionSlotManuallyAsAdmin(opts: {
  bookingId: string;
  date: string;
  startTime: string;
  endTime: string;
  note?: string | null;
}): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; mailWarning?: string }
  | { ok: false; status: number; error: string }
> {
  const found = await findRdvInscriptionBookingById({ bookingId: opts.bookingId });
  if (!found) {
    return { ok: false, status: 404, error: "Réservation introuvable." };
  }
  if (
    found.status !== "pending" &&
    found.status !== "confirmed" &&
    found.status !== "cancelled"
  ) {
    return {
      ok: false,
      status: 400,
      error: "Cette réservation ne peut plus être modifiée (expirée).",
    };
  }

  const parsed = parseManualRdvSlot(opts);
  if (!parsed.ok) return { ok: false, status: 400, error: parsed.error };

  // L'événement Google lié a pu être repris par une autre famille entre-temps.
  const taken = await findActiveBookingByGoogleEvent({
    calendarId: found.googleCalendarId,
    eventId: found.googleEventId,
    etablissementId: found.etablissementId,
  });
  if (taken && taken.id !== found.id) {
    return {
      ok: false,
      status: 409,
      error:
        "L’événement Google de ce RDV est désormais réservé par une autre famille. Choisissez un créneau libre dans la liste.",
    };
  }

  const direction = await getRdvInscriptionDirectionBySlug(found.directionSlug, {
    etablissementId: found.etablissementId,
  });
  if (!direction) {
    return { ok: false, status: 404, error: "Direction introuvable." };
  }

  const previousStartAt = found.startAt;
  const previousEndAt = found.endAt;
  const note = String(opts.note || "").trim().slice(0, 1000) || null;

  const updated = await updateRdvInscriptionBookingSlot({
    bookingId: found.id,
    etablissementId: found.etablissementId,
    // Événement Google inchangé : déplacé ou recréé à la main par l’établissement.
    googleEventId: found.googleEventId,
    googleHtmlLink: found.googleHtmlLink,
    startAt: parsed.startAt,
    endAt: parsed.endAt,
    forceConfirmed: true,
  });
  if (!updated) {
    return { ok: false, status: 500, error: "Mise à jour impossible en base." };
  }

  const mail = await sendRdvInscriptionSlotChangedByAdminMail({
    page: directionPageSettings(direction),
    booking: updated,
    previousStartAt,
    previousEndAt,
    directionLabel: direction.label,
    directriceName: direction.directriceDisplayName,
    adminNote: note,
  });

  return { ok: true, booking: updated, mailWarning: mail.error };
}

/** Chemin d’erreur public sans forcer une direction (ex. lycée). */
export function rdvInscriptionErrorRedirectPath(
  directionSlug: string | null | undefined,
  error: string,
): string {
  const slug = String(directionSlug || "")
    .trim()
    .toLowerCase();
  if (slug && isValidDirectionSlug(slug)) {
    return `/rdv-inscription/${encodeURIComponent(slug)}?email_error=${encodeURIComponent(error)}`;
  }
  return `/rdv-inscription/confirme?ok=0&reason=invalid`;
}

/**
 * Parent ouvre le lien mail « autre créneau ».
 * Ne pose pas le cookie ici : à faire dans une Route Handler (Next 16).
 */
export async function consumeRdvRescheduleToken(
  tokenRaw: string,
): Promise<
  | {
      ok: true;
      redirectPath: string;
      directionSlug: string;
      gateSession: {
        email: string;
        etablissementId: string;
        directionSlug: string;
        exp: number;
      };
    }
  | { ok: false; error: string; directionSlug?: string }
> {
  const token = String(tokenRaw || "").trim();
  if (!token || token.length < 20) {
    return { ok: false, error: "Lien invalide." };
  }

  const found = await findBookingByRescheduleToken(token);
  if (!found) {
    return { ok: false, error: "Lien invalide ou déjà utilisé." };
  }

  if (
    !found.rescheduleTokenExpiresAt ||
    found.rescheduleTokenExpiresAt.getTime() <= Date.now()
  ) {
    return {
      ok: false,
      error: "Lien expiré. Contactez l’établissement pour un nouveau lien.",
      directionSlug: found.directionSlug,
    };
  }

  const directionSlug = found.directionSlug.trim().toLowerCase();
  const params = new URLSearchParams();
  params.set("rebook", "1");
  if (found.eleveId) params.set("eleveId", found.eleveId);
  if (found.studentFirstName) params.set("prenom", found.studentFirstName);
  if (found.studentLastName) params.set("nom", found.studentLastName);

  return {
    ok: true,
    directionSlug,
    redirectPath: `/rdv-inscription/${encodeURIComponent(directionSlug)}?${params.toString()}`,
    gateSession: {
      email: normalizeParentEmail(found.parentEmail),
      etablissementId: found.etablissementId,
      directionSlug,
      exp: Date.now() + RDV_EMAIL_GATE_TTL_MS,
    },
  };
}

export async function bookPublicRdvInscription(
  slug: string,
  input: RdvInscriptionBookInput,
): Promise<
  | { ok: true; pending: false; booking: RdvInscriptionBookingRow; mailWarning?: string }
  | { ok: false; status: number; error: string }
> {
  const config = await getRdvInscriptionConfig();
  const direction = await getRdvInscriptionDirectionBySlug(slug, { activeOnly: true });
  if (!direction?.googleCalendarId.trim()) {
    return { ok: false, status: 404, error: "Direction introuvable." };
  }
  if (!config.googleLinked) {
    return { ok: false, status: 503, error: "Agenda non connecté." };
  }

  if (!isValidRdvBookConfirmPhrase(input.confirmTyped)) {
    return {
      ok: false,
      status: 400,
      error: `Pour confirmer, saisissez ${RDV_BOOK_CONFIRM_PHRASE} dans le champ prévu.`,
    };
  }

  const studentFirstName = input.studentFirstName.trim();
  const studentLastName = input.studentLastName.trim();
  const parentEmail = input.parentEmail.trim().toLowerCase();
  const parentPhone = input.parentPhone.trim();
  const parentFirstName = input.parentFirstName?.trim() || "";
  const parentLastName = input.parentLastName?.trim() || "";
  const rdvAttendee =
    input.rdvAttendee === "madame" ||
    input.rdvAttendee === "monsieur" ||
    input.rdvAttendee === "les_deux"
      ? input.rdvAttendee
      : null;
  const eventId = input.eventId.trim();
  const niveauId = input.niveauId.trim();
  const createNew = Boolean(input.createNew);
  const eleveId = input.eleveId?.trim() || null;

  if (!eventId || !studentFirstName || !studentLastName || !parentEmail || !parentPhone) {
    return {
      ok: false,
      status: 400,
      error: "Créneau, élève, e-mail et téléphone sont requis.",
    };
  }
  if (!parentFirstName || !parentLastName) {
    return {
      ok: false,
      status: 400,
      error: "Indiquez le prénom et le nom du parent qui prend rendez-vous.",
    };
  }
  // rdvAttendee optionnel : utile seulement quand on déduit les parents du dossier ;
  // si le parent saisit son nom, on sait déjà qui vient.
  if (parentFirstName.length > 80 || parentLastName.length > 80) {
    return { ok: false, status: 400, error: "Nom / prénom du parent trop longs." };
  }
  if (!isValidParentEmail(parentEmail)) {
    return { ok: false, status: 400, error: "E-mail invalide." };
  }
  if (!isInscriptionLevelId(niveauId)) {
    return { ok: false, status: 400, error: "Niveau demandé invalide." };
  }
  const allowedLevels = inscriptionLevelsForDirectionSlug(slug);
  if (!allowedLevels.some((l) => l.id === niveauId)) {
    return { ok: false, status: 400, error: "Niveau non proposé pour cette direction." };
  }
  const niveauMeta = getInscriptionLevelMeta(niveauId);
  if (!niveauMeta) {
    return { ok: false, status: 400, error: "Niveau inconnu." };
  }
  const regimeRaw = String(input.regime || "")
    .trim()
    .toUpperCase();
  if (regimeRaw !== "DP" && regimeRaw !== "EXT" && regimeRaw !== "INT") {
    return {
      ok: false,
      status: 400,
      error: "Indiquez le régime demandé (externe, demi-pension ou interne).",
    };
  }
  const regime = regimeRaw;
  if (createNew) {
    return {
      ok: false,
      status: 400,
      error: "La création d’un nouveau dossier n’est pas disponible ici. Retrouvez l’élève déjà préinscrit.",
    };
  }
  if (!eleveId) {
    return {
      ok: false,
      status: 400,
      error: "Confirmez l’élève trouvé avant de réserver.",
    };
  }
  if (studentFirstName.length > 80 || studentLastName.length > 80) {
    return { ok: false, status: 400, error: "Nom / prénom trop longs." };
  }
  if (parentPhone.length > 40) {
    return { ok: false, status: 400, error: "Téléphone trop long." };
  }

  const hasPap = input.hasPap === "yes" || input.hasPap === "no" ? input.hasPap : null;
  if (!hasPap) {
    return { ok: false, status: 400, error: "Indiquez si l’élève a un PAP." };
  }
  const papS3Key = input.papS3Key?.trim() || null;
  const papFileName = input.papFileName?.trim() || null;
  const papMimeType = input.papMimeType?.trim() || null;
  const papBringToRdv = Boolean(input.papBringToRdv);
  if (hasPap === "yes" && !papS3Key && !papBringToRdv) {
    return {
      ok: false,
      status: 400,
      error:
        "Déposez le PAP ou confirmez que vous l’apporterez au rendez-vous (obligatoire le jour J).",
    };
  }

  const etablissementOrigineRne = input.etablissementOrigineRne?.trim() || null;
  const etablissementOrigineLabel = input.etablissementOrigineLabel?.trim() || null;
  const etablissementOrigineAdresse = input.etablissementOrigineAdresse?.trim() || null;
  if (!etablissementOrigineLabel) {
    return { ok: false, status: 400, error: "Sélectionnez l’établissement d’origine." };
  }

  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) {
    return { ok: false, status: 503, error: "Établissement introuvable." };
  }

  if (eleveId) {
    const ok = await assertEleveAllowedForRdvParent({
      etablissementId: etabId,
      eleveId,
      parentEmail,
      studentFirstName,
      studentLastName,
      dateNaissance: input.studentDateNaissance,
    });
    if (!ok) {
      return {
        ok: false,
        status: 403,
        error: "Élève non rattaché à ces coordonnées parent.",
      };
    }
  }

  const resolvedEleveId = eleveId as string;

  await releaseExpiredPendings();

  // Changement de créneau : libère / remet à l’origine les RDV actifs du même élève.
  const supersede = await supersedeActiveBookingsForEleve({
    eleveId: resolvedEleveId,
    directionSlug: direction.slug,
    etablissementId: etabId,
    titlePattern: direction.eventTitlePattern,
    releaseMinHours: direction.releaseMinHours,
    keepEventId: eventId,
  });
  if (supersede.warnings.length) {
    console.warn("[rdv-inscription] supersede warnings:", supersede.warnings);
  }

  const existing = await findActiveBookingByGoogleEvent({
    calendarId: direction.googleCalendarId,
    eventId,
  });
  if (existing) {
    return { ok: false, status: 409, error: "Ce créneau vient d’être pris." };
  }

  const bookingId = randomUUID();
  const holdExpiresAt = new Date(Date.now() + RDV_CONFIRM_TTL_MS);

  const hold = await holdInscriptionCalendarEvent({
    calendarId: direction.googleCalendarId,
    eventId,
    titlePattern: direction.eventTitlePattern,
    bookingId,
  });

  if (!hold.ok) {
    const status =
      hold.reason === "already_booked"
        ? 409
        : hold.reason === "not_found" || hold.reason === "past" || hold.reason === "title_mismatch"
          ? 410
          : 502;
    return { ok: false, status, error: hold.message };
  }

  let pendingBooking: RdvInscriptionBookingRow;
  try {
    pendingBooking = await insertRdvInscriptionBooking({
      bookingId,
      directionId: direction.id,
      directionSlug: direction.slug,
      googleEventId: eventId,
      googleCalendarId: direction.googleCalendarId,
      googleHtmlLink: hold.htmlLink,
      startAt: new Date(hold.startAt),
      endAt: new Date(hold.endAt),
      studentFirstName,
      studentLastName,
      parentEmail,
      parentPhone,
      parentFirstName,
      parentLastName,
      rdvAttendee,
      niveauId: niveauMeta.id,
      niveauLabel: niveauMeta.label,
      regime,
      eleveId,
      createNew,
      hasPap,
      papS3Key,
      papFileName,
      papMimeType,
      papBringToRdv: hasPap === "yes" && !papS3Key ? true : papBringToRdv,
      etablissementOrigineRne,
      etablissementOrigineLabel,
      etablissementOrigineAdresse,
      status: "pending",
      confirmToken: null,
      // Filet si la finalisation échoue : libère le créneau après TTL.
      confirmExpiresAt: holdExpiresAt,
    });
  } catch (e) {
    try {
      await releaseInscriptionCalendarHold({
        calendarId: direction.googleCalendarId,
        eventId,
        bookingId,
      });
    } catch {
      /* ignore */
    }
    const msg = e instanceof Error ? e.message : String(e);
    if (/unique|duplicate/i.test(msg)) {
      return { ok: false, status: 409, error: "Ce créneau vient d’être pris." };
    }
    throw e;
  }

  const confirmed = await finalizeRdvInscriptionBookingConfirmation({
    ...pendingBooking,
    etablissementId: etabId,
  });
  if (!confirmed.ok) {
    return {
      ok: false,
      status:
        confirmed.error === "taken"
          ? 409
          : confirmed.error === "expired"
            ? 410
            : 500,
      error: confirmed.message,
    };
  }

  return {
    ok: true,
    pending: false,
    booking: confirmed.booking,
    mailWarning: confirmed.mailWarning,
  };
}

type BookingWithEtab = RdvInscriptionBookingRow & { etablissementId: string };

/**
 * Finalise une réservation pending : agenda Google, statut confirmed, mails récap + ICS.
 * Utilisé à la réservation publique, via lien legacy, ou confirmation admin.
 */
async function finalizeRdvInscriptionBookingConfirmation(
  found: BookingWithEtab,
): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; already?: boolean; mailWarning?: string }
  | { ok: false; error: "invalid" | "expired" | "taken" | "error"; message: string }
> {
  if (found.status === "confirmed") {
    return { ok: true, booking: found, already: true };
  }

  if (found.status !== "pending") {
    return { ok: false, error: "invalid", message: "Cette demande n’est plus valide." };
  }

  if (found.confirmExpiresAt && new Date(found.confirmExpiresAt).getTime() <= Date.now()) {
    try {
      await releaseInscriptionCalendarHold({
        calendarId: found.googleCalendarId,
        eventId: found.googleEventId,
        bookingId: found.id,
      });
    } catch {
      /* ignore */
    }
    await markRdvInscriptionBookingExpired({
      bookingId: found.id,
      etablissementId: found.etablissementId,
    });
    return {
      ok: false,
      error: "expired",
      message: "Le lien a expiré. Merci de reprendre un créneau.",
    };
  }

  const direction = await getRdvInscriptionDirectionBySlug(found.directionSlug, {
    etablissementId: found.etablissementId,
  });
  if (!direction) {
    return { ok: false, error: "error", message: "Direction introuvable." };
  }

  let eleveId = found.eleveId;
  let matchStatus: "confirmed" | "created" = found.eleveId ? "confirmed" : "created";

  if (found.createNew || !eleveId) {
    try {
      eleveId = await createPreinscritFromRdvBooking({
        etablissementId: found.etablissementId,
        nom: found.studentLastName,
        prenom: found.studentFirstName,
        parentEmail: found.parentEmail,
        parentPhone: found.parentPhone,
        parentFirstName: found.parentFirstName,
        parentLastName: found.parentLastName,
        niveauLabel: found.niveauLabel,
        directionSlug: found.directionSlug,
      });
      matchStatus = "created";
    } catch (e) {
      console.error("[rdv-inscription] création préinscrit:", e);
      return {
        ok: false,
        error: "error",
        message: "Impossible de créer le dossier élève.",
      };
    }
  } else {
    const ok = await assertEleveStillMatchesRdvBooking({
      etablissementId: found.etablissementId,
      eleveId,
      parentEmail: found.parentEmail,
      studentFirstName: found.studentFirstName,
      studentLastName: found.studentLastName,
    });
    if (!ok) {
      return {
        ok: false,
        error: "error",
        message: "Élève non rattaché à ces coordonnées.",
      };
    }
    matchStatus = "confirmed";
  }

  const dossierInscriptionUrl = await tenantAbsolutePath(
    `/eleves/dossier/${encodeURIComponent(eleveId)}/inscription`,
  );
  const reconfirmToken = randomBytes(32).toString("hex");
  const fratrieLine = await rdvFratrieLine({
    etablissementId: found.etablissementId,
    eleveId,
    parentEmail: found.parentEmail,
  });

  const gcal = await confirmInscriptionCalendarEvent({
    fratrieLine,
    calendarId: found.googleCalendarId,
    eventId: found.googleEventId,
    bookingId: found.id,
    studentFirstName: found.studentFirstName,
    studentLastName: found.studentLastName,
    parentEmail: found.parentEmail,
    parentPhone: found.parentPhone,
    parentFirstName: found.parentFirstName,
    parentLastName: found.parentLastName,
    rdvAttendee: found.rdvAttendee,
    niveauLabel: found.niveauLabel,
    regime: found.regime,
    dossierInscriptionUrl,
    hasPap: found.hasPap,
    papBringToRdv: found.papBringToRdv,
    papUploaded: Boolean(found.papS3Key),
    etablissementOrigineLabel: found.etablissementOrigineLabel,
  });

  if (!gcal.ok) {
    if (gcal.reason === "already_booked") {
      return { ok: false, error: "taken", message: gcal.message };
    }
    return { ok: false, error: "error", message: gcal.message };
  }

  const booking = await markRdvInscriptionBookingConfirmed({
    bookingId: found.id,
    etablissementId: found.etablissementId,
    googleHtmlLink: gcal.htmlLink,
    eleveId,
    matchStatus,
    reconfirmToken,
  });
  if (!booking) {
    return { ok: false, error: "error", message: "Confirmation impossible." };
  }

  try {
    const { attachRdvBookingExtrasToEleve } = await import(
      "@/app/lib/rdv-inscription-eleve-extras"
    );
    await attachRdvBookingExtrasToEleve({
      etablissementId: found.etablissementId,
      eleveId,
      booking: found,
    });
  } catch (e) {
    console.error("[rdv-inscription] attach extras:", e);
  }

  if (matchStatus === "created" && direction.notifyEmail) {
    await sendRdvInscriptionCreatedPreinscritNotify({
      page: directionPageSettings(direction),
      booking,
      directionLabel: direction.label,
      dossierUrl: dossierInscriptionUrl,
    });
  }

  const mail = await sendRdvInscriptionConfirmationMails({
    page: directionPageSettings(direction),
    booking,
    directionLabel: direction.label,
    directriceName: direction.directriceDisplayName,
  });

  return {
    ok: true,
    booking,
    mailWarning: mail.error,
  };
}

/** Lien e-mail legacy (anciennes réservations pending). */
export async function confirmPublicRdvInscription(token: string): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; already?: boolean; mailWarning?: string }
  | { ok: false; error: "invalid" | "expired" | "taken" | "error"; message: string }
> {
  const found = await findBookingByConfirmToken(token);
  if (!found) {
    return { ok: false, error: "invalid", message: "Lien de validation invalide ou déjà utilisé." };
  }
  return finalizeRdvInscriptionBookingConfirmation(found);
}

/** Confirmation manuelle depuis l’admin (dégager un « En attente mail »). */
export async function confirmRdvInscriptionBookingAsAdmin(bookingId: string): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; already?: boolean; mailWarning?: string }
  | { ok: false; status: number; error: string }
> {
  const found = await findRdvInscriptionBookingById({ bookingId });
  if (!found) {
    return { ok: false, status: 404, error: "Réservation introuvable." };
  }
  if (found.status === "confirmed") {
    return { ok: true, booking: found, already: true };
  }
  if (found.status !== "pending") {
    return {
      ok: false,
      status: 400,
      error: "Seules les réservations « En attente mail » peuvent être confirmées manuellement.",
    };
  }

  // Contourne l’expiration du lien : la direction valide explicitement.
  const result = await finalizeRdvInscriptionBookingConfirmation({
    ...found,
    confirmExpiresAt: null,
  });
  if (!result.ok) {
    const status =
      result.error === "taken" ? 409 : result.error === "expired" ? 410 : 500;
    return { ok: false, status, error: result.message };
  }
  return {
    ok: true,
    booking: result.booking,
    already: result.already,
    mailWarning: result.mailWarning,
  };
}

export async function reconfirmPublicRdvInscription(opts: {
  token: string;
  action: "ok" | "cancel";
}): Promise<
  | { ok: true; booking: RdvInscriptionBookingRow; action: "ok" | "cancel" }
  | { ok: false; error: string; message: string }
> {
  const found = await findBookingByReconfirmToken(opts.token);
  if (!found || found.status !== "confirmed") {
    return {
      ok: false,
      error: "invalid",
      message: "Lien de reconfirmation invalide.",
    };
  }
  if (found.reconfirmStatus === "ok" || found.reconfirmStatus === "cancelled") {
    return { ok: true, booking: found, action: found.reconfirmStatus === "ok" ? "ok" : "cancel" };
  }

  const now = new Date();
  if (opts.action === "ok") {
    const booking = await markRdvInscriptionReconfirm({
      bookingId: found.id,
      etablissementId: found.etablissementId,
      status: "ok",
    });
    if (!booking) {
      return { ok: false, error: "error", message: "Mise à jour impossible." };
    }
    try {
      await markParentReconfirmedOnCalendar({
        calendarId: found.googleCalendarId,
        eventId: found.googleEventId,
        bookingId: found.id,
        reconfirmedAt: now,
      });
    } catch (e) {
      console.error("[rdv-inscription] reconfirm GCal:", e);
    }
    return { ok: true, booking, action: "ok" };
  }

  const direction = await getRdvInscriptionDirectionBySlug(found.directionSlug, {
    etablissementId: found.etablissementId,
  });

  // Base d'abord : un créneau remis libre ne doit plus être rattaché à un RDV actif.
  const booking = await markRdvInscriptionReconfirm({
    bookingId: found.id,
    etablissementId: found.etablissementId,
    status: "cancelled",
  });
  if (!booking) {
    return { ok: false, error: "error", message: "Annulation impossible." };
  }

  try {
    if (direction) {
      const freed = await freeSlotAfterFamilyChange({
        booking: found,
        titlePattern: direction.eventTitlePattern,
        releaseMinHours: direction.releaseMinHours,
        reason: "Annulé par la famille (reconfirmation)",
      });
      if (!freed.ok) {
        // Créneau resté masqué : réparable via « Créneaux masqués » dans le paramétrage.
        console.error("[rdv-inscription] cancel GCal:", { eventId: found.googleEventId }, freed.message);
      }
    } else {
      await cancelConfirmedInscriptionEvent({
        calendarId: found.googleCalendarId,
        eventId: found.googleEventId,
        bookingId: found.id,
      });
    }
  } catch (e) {
    console.error("[rdv-inscription] cancel GCal:", e);
  }

  if (direction?.notifyEmail) {
    const { sendRdvInscriptionCancelledByParentNotify } = await import(
      "@/app/lib/rdv-inscription-mail"
    );
    await sendRdvInscriptionCancelledByParentNotify({
      page: directionPageSettings(direction),
      booking,
      directionLabel: direction.label,
    });
  }

  return { ok: true, booking, action: "cancel" };
}

/** Cron : envoie les mails J-7 « toujours OK ? ». Silence parent = RDV conservé. */
export async function processRdvInscriptionReconfirmMails(opts?: {
  etablissementId?: string;
}): Promise<{ sent: number; errors: string[] }> {
  const due = await listBookingsDueForReconfirmMail({
    etablissementId: opts?.etablissementId,
    limit: 40,
  });
  let sent = 0;
  const errors: string[] = [];

  for (const b of due) {
    const direction = await getRdvInscriptionDirectionBySlug(b.directionSlug, {
      etablissementId: b.etablissementId,
    });
    if (!direction) {
      errors.push(`${b.id}: direction introuvable`);
      continue;
    }
    const okUrl = await tenantAbsolutePath(
      `/rdv-inscription/reconfirm?token=${encodeURIComponent(b.reconfirmToken)}&action=ok`,
    );
    const cancelUrl = await tenantAbsolutePath(
      `/rdv-inscription/reconfirm?token=${encodeURIComponent(b.reconfirmToken)}&action=cancel`,
    );
    const mail = await sendRdvInscriptionReconfirmMail({
      page: directionPageSettings(direction),
      booking: b,
      directionLabel: direction.label,
      directriceName: direction.directriceDisplayName,
      okUrl,
      cancelUrl,
    });
    if (!mail.sent) {
      errors.push(`${b.id}: ${mail.error || "envoi échoué"}`);
      continue;
    }
    await markRdvInscriptionReconfirmMailSent({
      bookingId: b.id,
      etablissementId: b.etablissementId,
    });
    sent += 1;
  }

  return { sent, errors };
}
