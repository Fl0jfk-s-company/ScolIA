import "server-only";

import {
  eventTitleMatchesPattern,
  type RdvInscriptionSlot,
} from "@/app/lib/rdv-inscription-types";
import { getRdvInscriptionGoogleAccessToken } from "@/app/lib/rdv-inscription-oauth";
import {
  SCOLA_BOOKED_PROP,
  SCOLA_BOOKING_ID_PROP,
  SCOLA_PENDING_PROP,
  privatePatchClearing,
  privatePatchClearingAllScola,
} from "@/app/lib/rdv-inscription-gcal-props";

export { SCOLA_BOOKED_PROP, SCOLA_BOOKING_ID_PROP, SCOLA_PENDING_PROP };

const GCAL_BASE = "https://www.googleapis.com/calendar/v3";
/** Couleur Google Agenda « Paon » (bleu paon). */
export const GCAL_COLOR_PAON = "7";

type GCalEventDate = {
  dateTime?: string;
  date?: string;
  timeZone?: string;
};

type GCalEvent = {
  id?: string;
  status?: string;
  summary?: string;
  description?: string;
  htmlLink?: string;
  start?: GCalEventDate;
  end?: GCalEventDate;
  extendedProperties?: {
    private?: Record<string, string>;
    shared?: Record<string, string>;
  };
  attendees?: Array<{ email?: string; displayName?: string }>;
  transparency?: string;
  etag?: string;
  /** Dernière modification (RFC 3339). */
  updated?: string;
};

/** Une marque « en attente » plus récente que ça peut être une réservation en cours. */
const FRESH_PENDING_MARKER_MS = 10 * 60 * 1000;

function encodeCalendarId(calendarId: string): string {
  return encodeURIComponent(calendarId);
}

const GCAL_FETCH_TIMEOUT_MS = 20_000;
const GCAL_FETCH_MAX_ATTEMPTS = 3;

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** Cause réseau undici souvent cachée dans `error.cause` (ex. ECONNRESET). */
function describeNetworkError(err: unknown): string {
  const parts: string[] = [];
  let cur: unknown = err;
  for (let depth = 0; depth < 4 && cur; depth += 1) {
    if (cur instanceof Error) {
      const code =
        "code" in cur && typeof (cur as { code?: unknown }).code === "string"
          ? (cur as { code: string }).code
          : null;
      parts.push(code ? `${cur.message} (${code})` : cur.message);
      cur = cur.cause;
      continue;
    }
    parts.push(String(cur));
    break;
  }
  return parts.filter(Boolean).join(" ← ") || "erreur réseau";
}

function isTransientGoogleNetworkError(err: unknown): boolean {
  const blob = describeNetworkError(err);
  return /fetch failed|ECONNRESET|ETIMEDOUT|ENOTFOUND|EAI_AGAIN|UND_ERR|socket|network|aborted|timeout/i.test(
    blob,
  );
}

function googleNetworkError(err: unknown): Error {
  const detail = describeNetworkError(err);
  return new Error(
    `Google Calendar inaccessible (réseau). Réessayez dans un instant. Détail : ${detail}`,
  );
}

async function gcalFetch(
  accessToken: string,
  path: string,
  init?: RequestInit,
): Promise<Response> {
  const url = `${GCAL_BASE}${path}`;
  let lastErr: unknown;
  for (let attempt = 1; attempt <= GCAL_FETCH_MAX_ATTEMPTS; attempt += 1) {
    try {
      const externalSignal = init?.signal;
      const timeoutSignal = AbortSignal.timeout(GCAL_FETCH_TIMEOUT_MS);
      const signal =
        externalSignal && typeof AbortSignal.any === "function"
          ? AbortSignal.any([externalSignal, timeoutSignal])
          : timeoutSignal;

      return await fetch(url, {
        ...init,
        signal,
        headers: {
          Authorization: `Bearer ${accessToken}`,
          "Content-Type": "application/json",
          ...(init?.headers || {}),
        },
      });
    } catch (e) {
      lastErr = e;
      if (!isTransientGoogleNetworkError(e) || attempt === GCAL_FETCH_MAX_ATTEMPTS) {
        throw googleNetworkError(e);
      }
      await sleep(300 * 2 ** (attempt - 1));
    }
  }
  throw googleNetworkError(lastErr);
}

function eventStartEnd(ev: GCalEvent): { startAt: string; endAt: string } | null {
  const startRaw = ev.start?.dateTime || ev.start?.date;
  const endRaw = ev.end?.dateTime || ev.end?.date;
  if (!startRaw || !endRaw) return null;
  const start = new Date(startRaw);
  const end = new Date(endRaw);
  if (Number.isNaN(start.getTime()) || Number.isNaN(end.getTime())) return null;
  return { startAt: start.toISOString(), endAt: end.toISOString() };
}

export function isScolaBookedEvent(ev: GCalEvent): boolean {
  const priv = ev.extendedProperties?.private || {};
  return priv[SCOLA_BOOKED_PROP] === "true";
}

export function isScolaPendingEvent(ev: GCalEvent): boolean {
  const priv = ev.extendedProperties?.private || {};
  return priv[SCOLA_PENDING_PROP] === "true";
}

export function isScolaHeldEvent(ev: GCalEvent): boolean {
  return isScolaBookedEvent(ev) || isScolaPendingEvent(ev);
}

export type ListInscriptionSlotsResult = {
  slots: RdvInscriptionSlot[];
  /** Titres d’événements à venir (hors annulés), pour diagnostiquer un motif incorrect. */
  sampleTitles: string[];
  /** Nombre d’événements à venir lus sur l’agenda (avant filtre motif). */
  upcomingEventCount: number;
};

async function listCalendarEventsInHorizon(opts: {
  calendarId: string;
  horizonDays: number;
  accessToken: string;
}): Promise<{ now: Date; items: GCalEvent[] }> {
  const calendarId = opts.calendarId.trim();
  const now = new Date();
  if (!calendarId) return { now, items: [] };

  const horizon = new Date(now.getTime() + Math.max(1, opts.horizonDays) * 24 * 60 * 60 * 1000);
  const items: GCalEvent[] = [];
  let pageToken: string | undefined;

  // Sans pagination, maxResults=250 coupe les créneaux lointains sur un agenda chargé
  // (réunions / cours avant décembre → les RDV de décembre n’apparaissent jamais).
  for (let page = 0; page < 20; page += 1) {
    const params = new URLSearchParams({
      timeMin: now.toISOString(),
      timeMax: horizon.toISOString(),
      singleEvents: "true",
      orderBy: "startTime",
      maxResults: "250",
    });
    if (pageToken) params.set("pageToken", pageToken);

    const res = await gcalFetch(
      opts.accessToken,
      `/calendars/${encodeCalendarId(calendarId)}/events?${params.toString()}`,
    );
    if (!res.ok) {
      const body = await res.text();
      throw new Error(`Google Calendar list events (${res.status}) : ${body.slice(0, 400)}`);
    }

    const data = (await res.json()) as { items?: GCalEvent[]; nextPageToken?: string };
    if (data.items?.length) items.push(...data.items);
    pageToken = data.nextPageToken?.trim() || undefined;
    if (!pageToken) break;
  }

  return { now, items };
}

export async function listAvailableInscriptionSlots(opts: {
  calendarId: string;
  titlePattern: string;
  horizonDays: number;
  accessToken?: string;
}): Promise<RdvInscriptionSlot[]> {
  const detailed = await listAvailableInscriptionSlotsDetailed(opts);
  return detailed.slots;
}

export async function listAvailableInscriptionSlotsDetailed(opts: {
  calendarId: string;
  titlePattern: string;
  horizonDays: number;
  accessToken?: string;
}): Promise<ListInscriptionSlotsResult> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const calendarId = opts.calendarId.trim();
  if (!calendarId) {
    return { slots: [], sampleTitles: [], upcomingEventCount: 0 };
  }

  const { now, items } = await listCalendarEventsInHorizon({
    calendarId,
    horizonDays: opts.horizonDays,
    accessToken,
  });

  const slots: RdvInscriptionSlot[] = [];
  const sampleTitles: string[] = [];
  let upcomingEventCount = 0;

  for (const ev of items) {
    if (!ev.id || ev.status === "cancelled") continue;
    const summary = (ev.summary || "").trim() || "(sans titre)";
    const bounds = eventStartEnd(ev);
    if (!bounds) continue;
    if (new Date(bounds.startAt).getTime() < now.getTime() - 60_000) continue;

    upcomingEventCount += 1;
    if (sampleTitles.length < 12 && !sampleTitles.includes(summary)) {
      sampleTitles.push(summary);
    }

    if (isScolaHeldEvent(ev)) continue;
    if (/^annul[eé]/i.test(summary)) continue;
    if (!eventTitleMatchesPattern(summary, opts.titlePattern)) continue;

    slots.push({
      eventId: ev.id,
      calendarId,
      title: summary,
      startAt: bounds.startAt,
      endAt: bounds.endAt,
      htmlLink: ev.htmlLink?.trim() || null,
    });
  }

  return { slots, sampleTitles, upcomingEventCount };
}

export type HiddenInscriptionSlot = {
  eventId: string;
  title: string;
  startAt: string;
  endAt: string;
  /** Marque ScolIA qui masque le créneau. */
  marker: "booked" | "pending";
  /** Réservation référencée par la marque (peut ne plus exister ou être close). */
  markerBookingId: string | null;
};

/**
 * Créneaux à venir dont le titre correspond au motif mais qui portent encore une marque
 * ScolIA (réservé / en attente) : ils sont masqués de la liste publique.
 * Ne dit pas si la marque est légitime : à croiser avec les réservations actives en base.
 */
export async function listHiddenInscriptionSlots(opts: {
  calendarId: string;
  titlePattern: string;
  horizonDays: number;
  accessToken?: string;
}): Promise<HiddenInscriptionSlot[]> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const calendarId = opts.calendarId.trim();
  if (!calendarId) return [];

  const { now, items } = await listCalendarEventsInHorizon({
    calendarId,
    horizonDays: opts.horizonDays,
    accessToken,
  });

  const hidden: HiddenInscriptionSlot[] = [];
  for (const ev of items) {
    if (!ev.id || ev.status === "cancelled") continue;
    if (!isScolaHeldEvent(ev)) continue;
    const summary = (ev.summary || "").trim();
    if (!summary || /^annul[eé]/i.test(summary)) continue;
    if (!eventTitleMatchesPattern(summary, opts.titlePattern)) continue;
    const bounds = eventStartEnd(ev);
    if (!bounds) continue;
    if (new Date(bounds.startAt).getTime() < now.getTime() - 60_000) continue;
    const priv = ev.extendedProperties?.private || {};
    hidden.push({
      eventId: ev.id,
      title: summary,
      startAt: bounds.startAt,
      endAt: bounds.endAt,
      marker: isScolaBookedEvent(ev) ? "booked" : "pending",
      markerBookingId: priv[SCOLA_BOOKING_ID_PROP]?.trim() || null,
    });
  }
  return hidden;
}

/**
 * Efface les marques ScolIA d'un créneau masqué à tort (aucune réservation active).
 * Revérifie l'événement juste avant (toujours marqué, titre libre) et protège par etag.
 * L'appelant DOIT avoir vérifié en base qu'aucune réservation active n'utilise ce créneau.
 */
export async function clearOrphanInscriptionMarkers(opts: {
  calendarId: string;
  eventId: string;
  titlePattern: string;
  accessToken?: string;
}): Promise<{ ok: true; changed: boolean } | { ok: false; message: string }> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const current = await getCalendarEvent({
    calendarId: opts.calendarId,
    eventId: opts.eventId,
    accessToken,
  });
  if (!current?.id || current.status === "cancelled") {
    return { ok: false, message: "Créneau introuvable." };
  }
  if (!isScolaHeldEvent(current)) return { ok: true, changed: false };
  const summary = (current.summary || "").trim();
  if (/^annul[eé]/i.test(summary) || !eventTitleMatchesPattern(summary, opts.titlePattern)) {
    return { ok: false, message: "Le titre ne correspond plus à un créneau libre." };
  }
  // Une famille peut être en train de réserver : la marque est posée juste avant la ligne en base.
  const updatedMs = current.updated ? new Date(current.updated).getTime() : NaN;
  if (
    !isScolaBookedEvent(current) &&
    (!Number.isFinite(updatedMs) || Date.now() - updatedMs < FRESH_PENDING_MARKER_MS)
  ) {
    return {
      ok: false,
      message: "Réservation peut-être en cours sur ce créneau. Réessayez dans 10 minutes.",
    };
  }

  const ifMatch = current.etag?.trim();
  const res = await gcalFetch(
    accessToken,
    `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}?sendUpdates=none`,
    {
      method: "PATCH",
      headers: ifMatch ? { "If-Match": ifMatch } : undefined,
      body: JSON.stringify({
        extendedProperties: {
          private: privatePatchClearingAllScola(current.extendedProperties?.private),
          shared: current.extendedProperties?.shared || undefined,
        },
      }),
    },
  );
  if (res.status === 412) {
    return { ok: false, message: "Le créneau vient d'être modifié. Relancez la vérification." };
  }
  if (!res.ok) {
    const body = await res.text();
    return { ok: false, message: `Réparation Google échouée (${res.status}) : ${body.slice(0, 200)}` };
  }
  return { ok: true, changed: true };
}

export async function getCalendarEvent(opts: {
  calendarId: string;
  eventId: string;
  accessToken?: string;
}): Promise<GCalEvent | null> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const res = await gcalFetch(
    accessToken,
    `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}`,
  );
  if (res.status === 404) return null;
  if (!res.ok) {
    const body = await res.text();
    throw new Error(`Google Calendar get event (${res.status}) : ${body.slice(0, 400)}`);
  }
  return (await res.json()) as GCalEvent;
}

export type HoldCalendarEventResult =
  | {
      ok: true;
      startAt: string;
      endAt: string;
      htmlLink: string | null;
      originalTitle: string;
    }
  | { ok: false; reason: "not_found" | "already_booked" | "title_mismatch" | "past" | "error"; message: string };

/** Réserve temporairement le créneau (en attente de clic sur le lien mail). */
export async function holdInscriptionCalendarEvent(opts: {
  calendarId: string;
  eventId: string;
  titlePattern: string;
  bookingId: string;
  accessToken?: string;
}): Promise<HoldCalendarEventResult> {
  let accessToken: string;
  let current: GCalEvent | null;
  try {
    accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
    current = await getCalendarEvent({
      calendarId: opts.calendarId,
      eventId: opts.eventId,
      accessToken,
    });
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    return {
      ok: false,
      reason: "error",
      message: /réseau|fetch failed|ECONNRESET|ETIMEDOUT|ENOTFOUND|UND_ERR/i.test(msg)
        ? "Impossible de joindre Google Agenda (réseau). Réessayez dans un instant."
        : msg || "Impossible de réserver le créneau.",
    };
  }
  if (!current?.id) {
    return { ok: false, reason: "not_found", message: "Créneau introuvable." };
  }
  if (current.status === "cancelled") {
    return { ok: false, reason: "not_found", message: "Créneau annulé." };
  }
  if (isScolaHeldEvent(current)) {
    return { ok: false, reason: "already_booked", message: "Ce créneau vient d’être pris." };
  }
  const summary = (current.summary || "").trim();
  if (!eventTitleMatchesPattern(summary, opts.titlePattern)) {
    return {
      ok: false,
      reason: "title_mismatch",
      message: "Ce créneau n’est plus proposé pour les inscriptions.",
    };
  }
  const bounds = eventStartEnd(current);
  if (!bounds) {
    return { ok: false, reason: "error", message: "Horaires d’événement invalides." };
  }
  if (new Date(bounds.startAt).getTime() < Date.now() - 60_000) {
    return { ok: false, reason: "past", message: "Ce créneau est déjà passé." };
  }

  const priv = {
    ...(current.extendedProperties?.private || {}),
    [SCOLA_PENDING_PROP]: "true",
    [SCOLA_BOOKING_ID_PROP]: opts.bookingId,
  };

  const ifMatch = current.etag?.trim();
  let res: Response;
  try {
    res = await gcalFetch(
      accessToken,
      `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}`,
      {
        method: "PATCH",
        headers: ifMatch ? { "If-Match": ifMatch } : undefined,
        body: JSON.stringify({
          extendedProperties: {
            private: priv,
            shared: current.extendedProperties?.shared || undefined,
          },
        }),
      },
    );
  } catch (e) {
    const msg = e instanceof Error ? e.message : String(e);
    return {
      ok: false,
      reason: "error",
      message: /réseau|fetch failed|ECONNRESET|ETIMEDOUT|ENOTFOUND|UND_ERR/i.test(msg)
        ? "Impossible de joindre Google Agenda (réseau). Réessayez dans un instant."
        : msg || "Impossible de réserver le créneau.",
    };
  }

  if (res.status === 412) {
    return {
      ok: false,
      reason: "already_booked",
      message: "Ce créneau vient d’être pris par quelqu’un d’autre.",
    };
  }
  if (!res.ok) {
    const body = await res.text();
    return {
      ok: false,
      reason: "error",
      message: `Impossible de réserver le créneau (${res.status}) : ${body.slice(0, 300)}`,
    };
  }

  const updated = (await res.json()) as GCalEvent;
  return {
    ok: true,
    startAt: bounds.startAt,
    endAt: bounds.endAt,
    htmlLink: updated.htmlLink?.trim() || current.htmlLink?.trim() || null,
    originalTitle: summary,
  };
}

/** Libère un hold pending (lien expiré / abandon). */
export async function releaseInscriptionCalendarHold(opts: {
  calendarId: string;
  eventId: string;
  bookingId: string;
  accessToken?: string;
}): Promise<void> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const current = await getCalendarEvent({
    calendarId: opts.calendarId,
    eventId: opts.eventId,
    accessToken,
  });
  if (!current?.id) return;
  if (isScolaBookedEvent(current)) return;
  const currentPriv = current.extendedProperties?.private || {};
  if (currentPriv[SCOLA_BOOKING_ID_PROP] && currentPriv[SCOLA_BOOKING_ID_PROP] !== opts.bookingId) {
    return;
  }
  // `null` obligatoire : une clé simplement omise serait conservée par Google.
  const priv = privatePatchClearing(currentPriv, [SCOLA_PENDING_PROP, SCOLA_BOOKING_ID_PROP]);

  const res = await gcalFetch(
    accessToken,
    `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}`,
    {
      method: "PATCH",
      body: JSON.stringify({
        extendedProperties: {
          private: priv,
          shared: current.extendedProperties?.shared || undefined,
        },
      }),
    },
  );
  if (!res.ok) {
    const body = await res.text();
    throw new Error(`Libération Google échouée (${res.status}) : ${body.slice(0, 200)}`);
  }
}

export type BookCalendarEventResult =
  | {
      ok: true;
      event: GCalEvent;
      startAt: string;
      endAt: string;
      htmlLink: string | null;
    }
  | { ok: false; reason: "not_found" | "already_booked" | "title_mismatch" | "past" | "error"; message: string };

/** Confirme définitivement le créneau après validation e-mail. */
export async function confirmInscriptionCalendarEvent(opts: {
  calendarId: string;
  eventId: string;
  bookingId: string;
  studentFirstName: string;
  studentLastName: string;
  parentEmail: string;
  parentPhone: string;
  parentFirstName?: string | null;
  parentLastName?: string | null;
  rdvAttendee?: "madame" | "monsieur" | "les_deux" | null;
  niveauLabel?: string | null;
  regime?: "DP" | "EXT" | "INT" | string | null;
  dossierInscriptionUrl?: string | null;
  hasPap?: "yes" | "no" | null;
  papBringToRdv?: boolean;
  papUploaded?: boolean;
  etablissementOrigineLabel?: string | null;
  /** Ligne « Fratrie chez nous : … » déjà formatée ; vide si aucune. */
  fratrieLine?: string | null;
  accessToken?: string;
}): Promise<BookCalendarEventResult> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());

  const current = await getCalendarEvent({
    calendarId: opts.calendarId,
    eventId: opts.eventId,
    accessToken,
  });
  if (!current?.id) {
    return { ok: false, reason: "not_found", message: "Créneau introuvable." };
  }
  if (current.status === "cancelled") {
    return { ok: false, reason: "not_found", message: "Créneau annulé." };
  }
  if (isScolaBookedEvent(current)) {
    const priv = current.extendedProperties?.private || {};
    if (priv[SCOLA_BOOKING_ID_PROP] === opts.bookingId) {
      const bounds = eventStartEnd(current);
      if (!bounds) {
        return { ok: false, reason: "error", message: "Horaires d’événement invalides." };
      }
      return {
        ok: true,
        event: current,
        startAt: bounds.startAt,
        endAt: bounds.endAt,
        htmlLink: current.htmlLink?.trim() || null,
      };
    }
    return { ok: false, reason: "already_booked", message: "Ce créneau vient d’être pris." };
  }

  const bounds = eventStartEnd(current);
  if (!bounds) {
    return { ok: false, reason: "error", message: "Horaires d’événement invalides." };
  }
  if (new Date(bounds.startAt).getTime() < Date.now() - 60_000) {
    return { ok: false, reason: "past", message: "Ce créneau est déjà passé." };
  }

  const { buildRdvInscriptionGcalSummary, formatRdvAttendeeLabel } = await import(
    "@/app/lib/rdv-inscription-gcal-format"
  );
  const newTitle = buildRdvInscriptionGcalSummary({
    studentLastName: opts.studentLastName,
    studentFirstName: opts.studentFirstName,
    niveauLabel: opts.niveauLabel,
    regime: opts.regime,
  });
  const parentName = [opts.parentFirstName?.trim(), opts.parentLastName?.trim()]
    .filter(Boolean)
    .join(" ");
  const presentLabel = formatRdvAttendeeLabel(opts.rdvAttendee);
  const regimeCode = String(opts.regime || "")
    .trim()
    .toUpperCase();
  const descriptionLines = [
    `Élève : ${opts.studentFirstName.trim()} ${opts.studentLastName.trim()}`,
    opts.niveauLabel?.trim() ? `Niveau demandé : ${opts.niveauLabel.trim()}` : "",
    regimeCode === "DP" || regimeCode === "EXT" || regimeCode === "INT"
      ? `Régime : ${regimeCode}`
      : "",
    opts.etablissementOrigineLabel?.trim()
      ? `Établissement d’origine : ${opts.etablissementOrigineLabel.trim()}`
      : "",
    opts.hasPap === "yes"
      ? opts.papUploaded
        ? "PAP : oui (déposé en ligne)"
        : opts.papBringToRdv
          ? "PAP : oui — à apporter au rendez-vous"
          : "PAP : oui"
      : opts.hasPap === "no"
        ? "PAP : non"
        : "",
    opts.fratrieLine?.trim() || "",
    parentName ? `Parent : ${parentName}` : "",
    presentLabel ? `Présent au RDV : ${presentLabel}` : "",
    `E-mail parent : ${opts.parentEmail.trim()}`,
    `Téléphone parent : ${opts.parentPhone.trim()}`,
    opts.dossierInscriptionUrl?.trim()
      ? `Dossier inscription : ${opts.dossierInscriptionUrl.trim()}`
      : "",
    `Réf. : ${opts.bookingId}`,
  ].filter(Boolean);

  const priv = {
    ...privatePatchClearing(current.extendedProperties?.private, [SCOLA_PENDING_PROP]),
    [SCOLA_BOOKED_PROP]: "true",
    [SCOLA_BOOKING_ID_PROP]: opts.bookingId,
  };

  const patchBody: Record<string, unknown> = {
    summary: newTitle,
    description: descriptionLines.join("\n"),
    colorId: GCAL_COLOR_PAON,
    transparency: "opaque",
    extendedProperties: {
      private: priv,
      shared: current.extendedProperties?.shared || undefined,
    },
    // Pas d’invités Google : le parent reçoit déjà le mail ScolIA + ICS.
    // sendUpdates=all + attendees déclenchait « Invitation : répondre oui/non ».
    attendees: [],
  };

  const ifMatch = current.etag?.trim();
  const res = await gcalFetch(
    accessToken,
    `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}?sendUpdates=none`,
    {
      method: "PATCH",
      headers: ifMatch ? { "If-Match": ifMatch } : undefined,
      body: JSON.stringify(patchBody),
    },
  );

  if (res.status === 412) {
    return {
      ok: false,
      reason: "already_booked",
      message: "Ce créneau vient d’être pris par quelqu’un d’autre.",
    };
  }
  if (!res.ok) {
    const body = await res.text();
    return {
      ok: false,
      reason: "error",
      message: `Impossible de confirmer sur Google Agenda (${res.status}) : ${body.slice(0, 300)}`,
    };
  }

  const updated = (await res.json()) as GCalEvent;
  const updatedBounds = eventStartEnd(updated) || bounds;
  return {
    ok: true,
    event: updated,
    startAt: updatedBounds.startAt,
    endAt: updatedBounds.endAt,
    htmlLink: updated.htmlLink?.trim() || current.htmlLink?.trim() || null,
  };
}

/** Ajoute le ✓ de reconfirmation parent sur l’événement direction. */
export async function markParentReconfirmedOnCalendar(opts: {
  calendarId: string;
  eventId: string;
  bookingId: string;
  reconfirmedAt: Date;
  accessToken?: string;
}): Promise<{ ok: true } | { ok: false; message: string }> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const current = await getCalendarEvent({
    calendarId: opts.calendarId,
    eventId: opts.eventId,
    accessToken,
  });
  if (!current?.id) {
    return { ok: false, message: "Événement Google introuvable." };
  }

  const summary = (current.summary || "").trim();
  const newSummary = summary.startsWith("✓") ? summary : `✓ ${summary || "Rendez-vous"}`;
  const stamp = opts.reconfirmedAt.toLocaleString("fr-FR", {
    timeZone: "Europe/Paris",
    day: "numeric",
    month: "long",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
  const desc = (current.description || "").trim();
  const line = `Reconfirmation parent : OK le ${stamp}`;
  const newDesc = desc.includes("Reconfirmation parent :")
    ? desc.replace(/Reconfirmation parent :[^\n]*/i, line)
    : [desc, line].filter(Boolean).join("\n");

  const res = await gcalFetch(
    accessToken,
    `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}?sendUpdates=none`,
    {
      method: "PATCH",
      body: JSON.stringify({
        summary: newSummary,
        description: newDesc,
      }),
    },
  );
  if (!res.ok) {
    const body = await res.text();
    return { ok: false, message: `Patch Google échoué (${res.status}): ${body.slice(0, 200)}` };
  }
  return { ok: true };
}

/** Annule un RDV confirmé (parent a cliqué Annuler à J-7). */
export async function cancelConfirmedInscriptionEvent(opts: {
  calendarId: string;
  eventId: string;
  bookingId: string;
  accessToken?: string;
}): Promise<{ ok: true } | { ok: false; message: string }> {
  return retireInscriptionCalendarSlot({
    ...opts,
    reasonLine: "Annulé par le parent (reconfirmation J-7).",
  });
}

/**
 * Retire un créneau (pending ou confirmé) sans le remettre libre :
 * titre ANNULÉ, transparent, props ScolIA effacées — ne réapparaît pas dans la liste publique.
 */
export async function retireInscriptionCalendarSlot(opts: {
  calendarId: string;
  eventId: string;
  bookingId: string;
  reasonLine?: string;
  accessToken?: string;
}): Promise<{ ok: true } | { ok: false; message: string }> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const current = await getCalendarEvent({
    calendarId: opts.calendarId,
    eventId: opts.eventId,
    accessToken,
  });
  if (!current?.id) {
    return { ok: true };
  }

  const priv: Record<string, string> = {
    ...(current.extendedProperties?.private || {}),
  };
  const owned =
    !priv[SCOLA_BOOKING_ID_PROP] || priv[SCOLA_BOOKING_ID_PROP] === opts.bookingId;
  if (!owned) {
    return {
      ok: false,
      message: "Créneau rattaché à une autre réservation — retrait refusé.",
    };
  }

  const summary = (current.summary || "").trim();
  const newSummary = summary.startsWith("ANNULÉ")
    ? summary
    : `ANNULÉ — ${summary || "Rendez-vous"}`;
  const desc = [
    (current.description || "").trim(),
    opts.reasonLine?.trim() || "Créneau retiré par l’établissement.",
    `Réf. : ${opts.bookingId}`,
  ]
    .filter(Boolean)
    .join("\n");

  const res = await gcalFetch(
    accessToken,
    `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}?sendUpdates=none`,
    {
      method: "PATCH",
      body: JSON.stringify({
        summary: newSummary,
        description: desc,
        transparency: "transparent",
        attendees: [],
        extendedProperties: {
          // `null` obligatoire : une clé simplement omise serait conservée par Google.
          private: privatePatchClearingAllScola(priv),
          shared: current.extendedProperties?.shared || undefined,
        },
      }),
    },
  );
  if (!res.ok) {
    const body = await res.text();
    return {
      ok: false,
      message: `Retrait Google échoué (${res.status}): ${body.slice(0, 200)}`,
    };
  }
  return { ok: true };
}

/**
 * Remet un créneau confirmé à l’état « libre » (titre motif, sans props ScolIA)
 * pour qu’il réapparaisse dans la liste publique.
 */
export async function restoreInscriptionCalendarSlot(opts: {
  calendarId: string;
  eventId: string;
  bookingId: string;
  restoreTitle: string;
  /** Ligne de trace laissée dans la description (sinon description vidée). */
  traceLine?: string;
  accessToken?: string;
}): Promise<{ ok: true } | { ok: false; message: string }> {
  const accessToken = opts.accessToken || (await getRdvInscriptionGoogleAccessToken());
  const current = await getCalendarEvent({
    calendarId: opts.calendarId,
    eventId: opts.eventId,
    accessToken,
  });
  if (!current?.id) {
    return { ok: true };
  }

  const priv: Record<string, string> = {
    ...(current.extendedProperties?.private || {}),
  };
  const owned =
    !priv[SCOLA_BOOKING_ID_PROP] || priv[SCOLA_BOOKING_ID_PROP] === opts.bookingId;
  if (!owned) {
    return {
      ok: false,
      message: "Créneau rattaché à une autre réservation — restauration refusée.",
    };
  }
  const description = opts.traceLine?.trim() || "";

  const restoreTitle = opts.restoreTitle.trim() || "Rendez-vous inscription";
  const res = await gcalFetch(
    accessToken,
    `/calendars/${encodeCalendarId(opts.calendarId)}/events/${encodeURIComponent(opts.eventId)}?sendUpdates=none`,
    {
      method: "PATCH",
      body: JSON.stringify({
        summary: restoreTitle,
        description,
        transparency: "opaque",
        attendees: [],
        extendedProperties: {
          // `null` obligatoire : une clé simplement omise serait conservée par Google.
          private: privatePatchClearingAllScola(priv),
          shared: current.extendedProperties?.shared || undefined,
        },
      }),
    },
  );
  if (!res.ok) {
    const body = await res.text();
    return {
      ok: false,
      message: `Restauration Google échouée (${res.status}): ${body.slice(0, 200)}`,
    };
  }
  return { ok: true };
}
