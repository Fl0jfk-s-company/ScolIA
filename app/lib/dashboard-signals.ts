import {
  canViewCalendar,
  getRoleFlags,
  isAbsencePendingForManager,
  resolveAbsenceScope,
  type AbsenceRecord,
} from "@/app/lib/absences-types";
import { needsMakeupSlotsFromStaff } from "@/app/lib/absence-hours-treatment";
import {
  isAbsencePendingForProcessor,
  viewerCanSeeProcessorQueue,
  viewerIsAbsenceProcessor,
} from "@/app/lib/absences-admin-access";
import type { NotificationsConfig } from "@/app/lib/app-config-schemas";
import { absencesToday } from "@/app/lib/dashboard-absences";
import { moduleIdToPillarId, type DashboardPillarId } from "@/app/lib/dashboard-pillars";
import type { DashboardSignalSourceId } from "@/app/lib/dashboard-signals-parallel";
import { resolveDashboardSignalSource } from "@/app/lib/dashboard-signal-source";
import { tripsThisWeek, tripsToday, type TripIndexRow } from "@/app/lib/dashboard-trips";
import { isTripTravelDatePast } from "@/app/lib/travels-trip-helpers";
import { moduleHref } from "@/app/lib/pillar-module-routes";
import { canEnterTravelsDetail } from "@/app/lib/accueil-access";
import { pickExactCurrentWeekSheet } from "@/app/lib/dashboard-week-sheet-active";
import { compareStartTimes, parseTimeToMinutes } from "@/app/lib/dashboard-week-sheet-time";
import type { WeekSheetData, WeekSheetEvent } from "@/app/lib/dashboard-week-sheet-types";
import { WEEK_DAYS, type WeekDayKey } from "@/app/lib/dashboard-week-sheet-types";
import { canAccessHseModule, canCreateHseDemand, getHseRoleFlags, type HseRecordLike } from "@/app/lib/demandes-hse-access";
import { canCreatePhotocopiesDemand } from "@/app/lib/photocopies-couleur-access";
import { isPhotocopiesOpsHandler, photocopiesOpsPendingCount } from "@/app/lib/photocopies-couleur-ops";
import { isPhotocopieReadyUnseen } from "@/app/lib/photocopies-couleur-types";
import { directionRolesMatchEstablishmentRef, isAnyDirectionRole } from "@/app/lib/establishment-catalog";
import type { Establishment } from "@/app/lib/app-config-schemas";
import { calendarDateKeyParis } from "@/app/lib/domain-planning-dates";
import { hasRole } from "@/app/lib/intranet-role-utils";
import { canSeeInternatRollCallSignal } from "@/app/lib/internat-rbac";
import { resolveDirectionEtab } from "@/app/lib/travels-direction-dashboard";
import { normalizeRequestEmail } from "@/app/lib/requests-board";
import { isOwnRoomReservation } from "@/app/lib/prof-room-reservation-ownership";
import { subjectColorToHex } from "@/app/lib/prof-room-subject-colors";

export type DashboardShortcutTone = "neutral" | "info" | "action" | "warn";

/**
 * Notifs dashboard vie scolaire (absences / justificatifs / appels manquants).
 * Activé : matin ENT — signaux ops sur le dashboard.
 */
export const ENABLE_VS_ABSENCE_DASHBOARD_NOTIFS = true;
export const ENABLE_VS_APPELS_MANQUANTS_DASHBOARD_NOTIFS = true;
/**
 * Raccourcis dashboard pour vs-appels / vs-absences / sanctions / carnet.
 * Activé : modules VS matin utilisables (sanctions + carnet démasqués).
 */
export const ENABLE_VS_WIP_DASHBOARD_SHORTCUTS = true;

/** Slide d’un carrousel (salles en cours, sorties du jour, multi-signaux…). */
export type DashboardShortcutSlide = {
  id: string;
  label: string;
  detail?: string;
  badge?: string;
  /** Compteur rouge propre à cette face (tourniquet multi-signaux). */
  count?: number;
  /** Couleur d’accent (hex). */
  colorHex?: string;
  /** Lien spécifique à la slide (sinon href du shortcut). */
  href?: string;
};

export type DashboardShortcut = {
  id: string;
  pillarId: DashboardPillarId;
  moduleId: string;
  /** Source parallèle dashboard (timeout / cache). */
  signalSourceId?: DashboardSignalSourceId;
  href: string;
  label: string;
  rich?: boolean;
  badge?: string;
  detail?: string;
  tone?: DashboardShortcutTone;
  /** Emoji de tuile (sinon MODULE_EMOJI[moduleId]). */
  emoji?: string;
  /** Visible uniquement sur les sous-dashboards piliers (pas la grille home). */
  pillarOnly?: boolean;
  /** Si présent, la tuile fait défiler ces slides (~3 s). */
  slides?: DashboardShortcutSlide[];
};

export type DashboardTodayNewsItem = {
  id: string;
  title: string;
  time?: string;
  location?: string;
};

/** Notification actionnable (à traiter / attribuée) pour le badge global. */
export type DashboardNotification = {
  id: string;
  /** Module intranet pour pastille rouge sur la tuile / hub. */
  moduleId: string;
  signalSourceId?: DashboardSignalSourceId;
  label: string;
  count: number;
  href: string;
  detail: string;
};

/** Compteur rouge sur une tuile : match exact sur l’id, sinon orphelins du module (ex. dossiers partagés). */
export function notificationCountForShortcut(
  item: { id: string; moduleId: string; slides?: DashboardShortcutSlide[] },
  notifications: DashboardNotification[],
): number {
  const related = notifications.filter((n) => n.moduleId === item.moduleId && n.count > 0);
  if (related.length === 0) return 0;

  const exact = related.filter((n) => n.id === item.id);
  if (exact.length > 0) return exact.reduce((sum, n) => sum + n.count, 0);

  // Tuile multi-signaux (slides) : total des notifs du module pour le fallback,
  // le carrousel affiche ensuite le count par face.
  if (item.slides && item.slides.length > 0) {
    return related.reduce((sum, n) => sum + n.count, 0);
  }

  if (item.id !== item.moduleId) return 0;

  return related
    .filter((n) => n.id === item.moduleId || n.id.startsWith(`${item.moduleId}-`))
    .reduce((sum, n) => sum + n.count, 0);
}

/**
 * Compteur d’un module : plusieurs notifs du même module (ex. sorties à valider +
 * messages séjours) ne s’additionnent pas — on garde le max.
 */
export function notificationCountForModule(
  moduleId: string,
  notifications: DashboardNotification[],
): number {
  let max = 0;
  for (const n of notifications) {
    if (n.moduleId !== moduleId || n.count <= 0) continue;
    if (n.count > max) max = n.count;
  }
  return max;
}

/**
 * Pastille espace (sidebar) : max par module, puis somme entre modules distincts.
 * Évite le « ×2 » quand un même module a plusieurs signaux (sorties + messages, etc.).
 */
export function notificationCountForPillar(
  pillarId: DashboardPillarId,
  notifications: DashboardNotification[],
): number {
  const maxByModule = new Map<string, number>();
  for (const n of notifications) {
    if (n.count <= 0) continue;
    if (moduleIdToPillarId(n.moduleId) !== pillarId) continue;
    const prev = maxByModule.get(n.moduleId) ?? 0;
    if (n.count > prev) maxByModule.set(n.moduleId, n.count);
  }
  let total = 0;
  for (const count of maxByModule.values()) total += count;
  return total;
}

export type DashboardSignals = {
  shortcuts: DashboardShortcut[];
  todayNews: DashboardTodayNewsItem[];
  hasCurrentWeek: boolean;
  notifications: DashboardNotification[];
  /** Année scolaire courante de l’établissement (si connue). */
  anneeScolaireLabel?: string | null;
};

type DashboardSignalsInput = {
  roles: string[];
  userId: string;
  /** Better-Auth id — pour matcher createdBy historiques / supervision. */
  authUserId?: string | null;
  email: string;
  firstName?: string;
  lastName?: string;
  accessibleModuleIds: Set<string>;
  trips?: TripIndexRow[];
  absences?: AbsenceRecord[];
  reservations?: Array<{
    id: string;
    roomId: string;
    roomName?: string;
    startsAt: string;
    endsAt?: string;
    subject?: string;
    className?: string;
    status?: string;
    userId?: string;
    email?: string;
    bookedForOther?: boolean;
    bookedByUserId?: string;
    firstName?: string;
    lastName?: string;
    bookedByFirstName?: string;
    bookedByLastName?: string;
  }>;
  rooms?: Array<{ id: string; name: string }>;
  /** Couleurs matières (valeur Tailwind ou hex) pour le carrousel salles. */
  roomSubjectColors?: Record<string, string>;
  requestsBoard?: Array<{
    id: string;
    status: string;
    subject?: string;
    requesterName?: string;
    assignedTo?: {
      email?: string;
      claimedBy?: { email?: string; userId?: string | null } | null;
    };
  }>;
  photocopies?: Array<{
    id: string;
    status: string;
    etablissement?: string;
    createdBy?: { userId?: string; name?: string };
    nombrePhotocopies?: number;
  }>;
  /** E-mails des réceptionnaires impressions (file ops) — legacy. */
  photocopiesOpsEmails?: string[];
  /** True si l'utilisateur est réceptionnaire (Droits modules ou e-mails legacy). */
  photocopiesOpsHandler?: boolean;
  hse?: Array<HseRecordLike & { id: string }>;
  stagesPendingSignatures?: number;
  internatRollCallStatus?: "validee" | "en_cours" | "non_demarre" | "attente_activite" | null;
  weekSheet?: WeekSheetData | null;
  /** true si l’utilisateur a déjà soumis le pulse RH du jour. */
  moodPulseSubmittedToday?: boolean;
  /** true si l’émargement annuel du registre SST n’est pas encore fait. */
  sstEmargementPending?: boolean;
  /** Activité en cours d’après le planning RH. */
  planningNow?: {
    title: string;
    detail: string;
    start: string;
    end: string;
  } | null;
  establishments?: Establishment[];
  absenceNotifications?: NotificationsConfig | null;
  /** Dossiers cloud partagés invitant l'utilisateur, non encore ouverts. */
  unseenSharedFolders?: Array<{ id: string; name: string }>;
  /** Absences élèves à traiter (CPE). */
  vsAbsencesATraiter?: number;
  /** Motifs famille en attente de validation CPE. */
  vsAbsencesJustifFamille?: number;
  /** Créneaux du jour sans appel clôturé. */
  vsAppelsManquants?: number;
  /** Sanctions actives du jour (direction / CPE). */
  vsSanctionsAujourdhui?: number;
  /** Entrées carnet visibles famille non encore signées. */
  vsCarnetNonSignees?: number;
  /** Factures émises en retard de paiement. */
  facturesEnRetard?: number;
  /** Libellé année scolaire courante (ex. 2025-2026). */
  anneeScolaireLabel?: string | null;
  /** PAP / PAI / PPS non vus pour un prof (classes assignées). */
  unseenAccompagnementAlerts?: Array<{
    documentId: string;
    eleveId: string;
    eleveNom: string;
    elevePrenom: string;
    classe: string | null;
    kind: "pap" | "pai" | "pps" | "gevasco";
    title: string;
    detail: string;
  }>;
  /**
   * Créneaux EDT potentiellement vidés (tous les attendus `en_sortie`).
   * File process impact-engine — direction / CPE.
   */
  creneauxVidesCount?: number;
  /** Premier travelId concerné (lien détail si unique). */
  creneauxVidesTravelId?: string | null;
  /** Messages internes séjours non lus (direction / compta / créateur). */
  travelsUnreadMessages?: {
    tripCount: number;
    messageCount: number;
    firstTripId: string | null;
  };
};

function weekDayFromDateKey(dateKey: string): WeekDayKey | null {
  const d = new Date(`${dateKey}T12:00:00`);
  const wd = new Intl.DateTimeFormat("en-US", {
    timeZone: "Europe/Paris",
    weekday: "short",
  }).format(d);
  const map: Record<string, WeekDayKey> = {
    Mon: "mon",
    Tue: "tue",
    Wed: "wed",
    Thu: "thu",
    Fri: "fri",
  };
  return map[wd] ?? null;
}

function formatEventTime(ev: WeekSheetEvent): string | undefined {
  const start = ev.startTime?.trim();
  if (!start) return undefined;
  const end = ev.endTime?.trim();
  // Sans heure de fin valide : uniquement le début (« à 8h30 »), jamais de « – … » inventé.
  if (!end || parseTimeToMinutes(end) === null) return `à ${start}`;
  return `${start} – ${end}`;
}

function isDirectionRole(roles: string[]): boolean {
  return isAnyDirectionRole(roles) || getRoleFlags(roles).isDirection;
}

function isCompta(roles: string[]): boolean {
  return getRoleFlags(roles).isCompta;
}

function canSeeTodayTripHighlight(roles: string[]): boolean {
  if (isDirectionRole(roles) || isCompta(roles)) return false;
  return (
    hasRole(roles, "administratif") ||
    hasRole(roles, "accueil") ||
    hasRole(roles, "surveillant") ||
    hasRole(roles, "cpe") ||
    hasRole(roles, "professeur")
  );
}

function travelsTripHref(roles: string[], tripId: string, listHref: string): string {
  return canEnterTravelsDetail({ roles }) ? `/travels/${tripId}` : listHref;
}

function photocopiePendingForDirection(
  roles: string[],
  photocopies: Array<{
    status: string;
    etablissement?: string;
    createdBy?: { userId?: string; name?: string };
  }>,
  establishments: Establishment[],
): Array<{
  status: string;
  etablissement?: string;
  createdBy?: { userId?: string; name?: string };
}> {
  return photocopies.filter(
    (p) =>
      p.status === "EN_ATTENTE" &&
      directionRolesMatchEstablishmentRef(roles, p.etablissement, establishments),
  );
}

function personLabelFromAbsence(a: {
  displayName?: string;
  createdBy?: { name?: string };
  submittedBy?: { name?: string } | null;
}): string {
  return (
    a.displayName?.trim() ||
    a.submittedBy?.name?.trim() ||
    a.createdBy?.name?.trim() ||
    "Un agent"
  );
}

function photocopiesReadyForUser(
  userId: string,
  photocopies: Array<{
    status: string;
    readySeenAt?: string;
    createdBy?: { userId?: string };
  }>,
  altUserIds: Array<string | null | undefined> = [],
): number {
  const ids = new Set(
    [userId, ...altUserIds].map((x) => String(x || "").trim()).filter(Boolean),
  );
  return photocopies.filter(
    (p) =>
      isPhotocopieReadyUnseen(p) &&
      p.createdBy?.userId &&
      ids.has(p.createdBy.userId),
  ).length;
}

function slotTimeLabel(startsAt: string): string {
  const t = startsAt.slice(11, 16);
  return t ? t.replace(":", "h") : startsAt;
}

/** Horodatage local Europe/Paris `YYYY-MM-DDTHH:mm:ss` (aligné sur les créneaux salles). */
function parisNowLocalIso(d: Date = new Date()): string {
  const parts = Object.fromEntries(
    new Intl.DateTimeFormat("en-GB", {
      timeZone: "Europe/Paris",
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hour12: false,
    })
      .formatToParts(d)
      .filter((p) => p.type !== "literal")
      .map((p) => [p.type, p.value]),
  ) as Record<string, string>;
  const hour = parts.hour === "24" ? "00" : parts.hour;
  return `${parts.year}-${parts.month}-${parts.day}T${hour}:${parts.minute}:${parts.second}`;
}

function reservationComparable(iso: string): string {
  return String(iso || "").substring(0, 19);
}

function reservationEndsAt(r: { startsAt: string; endsAt?: string }): string {
  if (r.endsAt) return reservationComparable(r.endsAt);
  const start = reservationComparable(r.startsAt);
  // Créneaux module = 1 h (ex. 08h30 → 09h30), sans passer par Date (TZ serveur).
  const m = start.match(/^(\d{4}-\d{2}-\d{2})T(\d{2}):(\d{2}):(\d{2})/);
  if (!m) return start;
  const hour = String(Math.min(23, parseInt(m[2]!, 10) + 1)).padStart(2, "0");
  return `${m[1]}T${hour}:${m[3]}:${m[4]}`;
}

function isReservationLiveNow(
  r: { startsAt: string; endsAt?: string; status?: string },
  nowLocal: string,
): boolean {
  if (r.status === "CANCELLED") return false;
  const start = reservationComparable(r.startsAt);
  const end = reservationEndsAt(r);
  return start <= nowLocal && nowLocal < end;
}

function buildTodayNewsFromWeekSheet(
  weekSheet: WeekSheetData | null | undefined,
): { items: DashboardTodayNewsItem[]; hasCurrentWeek: boolean } {
  if (!weekSheet) return { items: [], hasCurrentWeek: false };
  const exact = pickExactCurrentWeekSheet(weekSheet);
  if (!exact) return { items: [], hasCurrentWeek: false };

  const todayKey = calendarDateKeyParis();
  const dayKey = weekDayFromDateKey(todayKey);
  if (!dayKey) return { items: [], hasCurrentWeek: true };

  const dayEvents = exact.events
    .filter((ev) => ev.day === dayKey)
    .sort((a, b) => compareStartTimes(a.startTime, b.startTime));

  return {
    hasCurrentWeek: true,
    items: dayEvents.map((ev) => ({
      id: ev.id,
      title: ev.title,
      time: formatEventTime(ev),
      location: ev.location,
    })),
  };
}

export function getDashboardSignals(input: DashboardSignalsInput): DashboardSignals {
  const {
    roles,
    userId,
    authUserId = null,
    email,
    firstName,
    lastName,
    accessibleModuleIds,
    trips = [],
    absences = [],
    reservations = [],
    rooms = [],
    roomSubjectColors = {},
    requestsBoard = [],
    photocopies = [],
    photocopiesOpsEmails = [],
    photocopiesOpsHandler = false,
    hse = [],
    stagesPendingSignatures = 0,
    internatRollCallStatus = null,
    weekSheet = null,
    establishments = [],
    absenceNotifications = null,
    unseenSharedFolders = [],
    vsAbsencesATraiter = 0,
    vsAbsencesJustifFamille = 0,
    vsAppelsManquants = 0,
    vsSanctionsAujourdhui = 0,
    vsCarnetNonSignees = 0,
    facturesEnRetard = 0,
    anneeScolaireLabel = null,
    unseenAccompagnementAlerts = [],
    creneauxVidesCount = 0,
    creneauxVidesTravelId = null,
    travelsUnreadMessages = null,
    sstEmargementPending = false,
  } = input;

  const shortcuts: DashboardShortcut[] = [];
  const notifications: DashboardNotification[] = [];
  const has = (moduleId: string) => accessibleModuleIds.has(moduleId);
  const emailNorm = normalizeRequestEmail(email || "");
  const viewerNames = { firstName, lastName };

  const pushNotif = (
    n: Omit<DashboardNotification, "signalSourceId"> & { signalSourceId?: DashboardSignalSourceId },
  ) => {
    // Même signal atteint par plusieurs rôles / modules : ne le compter qu'une fois.
    if (n.count > 0 && !notifications.some((x) => x.id === n.id)) {
      notifications.push({
        ...n,
        signalSourceId: n.signalSourceId ?? resolveDashboardSignalSource(n),
      });
    }
  };

  const pushShortcut = (s: DashboardShortcut) => {
    shortcuts.push({
      ...s,
      signalSourceId: s.signalSourceId ?? resolveDashboardSignalSource(s),
    });
  };

  // —— Élèves : Sorties ——
  if (has("travels")) {
    const travelsHome = moduleHref("travels");
    const todayTrips = tripsToday(trips);
    const weekTrips = tripsThisWeek(trips);

    // Signaux créneaux vidés (impact-engine) — direction / CPE / admin, pas l’UI appels.
    if (
      creneauxVidesCount > 0 &&
      (isDirectionRole(roles) ||
        hasRole(roles, "cpe") ||
        hasRole(roles, "admin") ||
        hasRole(roles, "orgAdmin"))
    ) {
      const href =
        creneauxVidesTravelId && canEnterTravelsDetail({ roles })
          ? `/travels/${creneauxVidesTravelId}`
          : travelsHome;
      pushNotif({
        id: "travels-creneaux-vides",
        moduleId: "travels",
        label: "Créneaux vidés",
        count: creneauxVidesCount,
        href,
        detail:
          "Cours où tous les élèves attendus sont en sortie — signal VS, pas de remplacement inventé",
      });
      pushShortcut({
        id: "travels-creneaux-vides",
        pillarId: "vie_scolaire",
        moduleId: "travels",
        href,
        label: "Créneaux vidés",
        rich: true,
        badge: String(creneauxVidesCount),
        detail: "Occupancy : classes 100 % en sortie",
        tone: "warn",
      });
    }

    const unreadTrips = travelsUnreadMessages?.tripCount ?? 0;
    const unreadMsgs = travelsUnreadMessages?.messageCount ?? 0;
    if (unreadMsgs > 0) {
      const unreadHref =
        unreadTrips === 1 && travelsUnreadMessages?.firstTripId
          ? travelsTripHref(roles, travelsUnreadMessages.firstTripId, travelsHome)
          : travelsHome;
      pushNotif({
        id: "travels-messages",
        moduleId: "travels",
        label: "Messages séjours",
        count: unreadMsgs,
        href: unreadHref,
        detail:
          unreadTrips <= 1
            ? unreadMsgs === 1
              ? "1 message interne à lire"
              : `${unreadMsgs} messages internes à lire`
            : `${unreadMsgs} messages à lire sur ${unreadTrips} séjours`,
      });
      pushShortcut({
        id: "travels-messages",
        pillarId: "vie_scolaire",
        moduleId: "travels",
        href: unreadHref,
        label: "Messages séjours",
        rich: true,
        badge: unreadMsgs === 1 ? "1 à lire" : `${unreadMsgs} à lire`,
        detail:
          unreadTrips <= 1
            ? "Fil interne direction / compta / organisateur"
            : `${unreadTrips} séjours concernés`,
        tone: "warn",
      });
    }

    if (canSeeTodayTripHighlight(roles) && todayTrips.length > 0) {
      const first = todayTrips[0]!;
      const travelColors = ["#0284c7", "#0369a1", "#0ea5e9", "#1d4ed8", "#075985"];
      pushShortcut({
        id: "travels-today",
        pillarId: "vie_scolaire",
        moduleId: "travels",
        href:
          todayTrips.length === 1
            ? travelsTripHref(roles, first.id, travelsHome)
            : travelsHome,
        label: first.data?.title || "Sortie scolaire",
        rich: true,
        badge: todayTrips.length > 1 ? `${todayTrips.length} sorties` : "Aujourd'hui",
        detail:
          todayTrips.length > 1
            ? `${todayTrips.length} sorties aujourd'hui`
            : first.data?.etablissement || "En cours aujourd'hui",
        tone: "action",
        slides:
          todayTrips.length > 1
            ? todayTrips.map((t, i) => ({
                id: t.id,
                label: t.data?.title || "Sortie scolaire",
                detail: t.data?.etablissement || undefined,
                badge: "Aujourd'hui",
                colorHex: travelColors[i % travelColors.length],
                href: travelsTripHref(roles, t.id, travelsHome),
              }))
            : undefined,
      });
    } else if (isCompta(roles)) {
      const n = trips.filter(
        (t) => t.status === "EN_ATTENTE_COMPTA" && !isTripTravelDatePast(t),
      ).length;
      if (n > 0) {
        pushShortcut({
          id: "travels-compta",
          pillarId: "vie_scolaire",
          moduleId: "travels",
          href: travelsHome,
          label: "Sorties scolaires",
          rich: true,
          badge: `${n} à traiter`,
          detail: n === 1 ? "1 séjour en attente compta" : `${n} séjours en attente compta`,
          tone: "warn",
        });
        pushNotif({
          id: "travels-compta",
          moduleId: "travels",
          label: "Sorties scolaires",
          count: n,
          href: travelsHome,
          detail: n === 1 ? "1 séjour en attente compta" : `${n} séjours en attente compta`,
        });
      } else {
        pushShortcut({
          id: "travels",
          pillarId: "vie_scolaire",
          moduleId: "travels",
          href: travelsHome,
          label: "Sorties scolaires",
        });
      }
    } else if (isDirectionRole(roles)) {
      const etab = resolveDirectionEtab(roles, establishments);
      const pending = trips.filter((t) => {
        if (t.status !== "EN_ATTENTE_DIR_INITIAL" && t.status !== "EN_ATTENTE_DIR_FINAL") return false;
        if (isTripTravelDatePast(t)) return false;
        if (!etab) return true;
        return (t.data?.etablissement || "Groupe Scolaire") === etab;
      });
      if (pending.length > 0) {
        pushShortcut({
          id: "travels-dir",
          pillarId: "vie_scolaire",
          moduleId: "travels",
          href: travelsHome,
          label: "Sorties scolaires",
          rich: true,
          badge: `${pending.length} à valider`,
          detail:
            pending.length === 1
              ? "1 séjour en attente de votre validation"
              : `${pending.length} séjours en attente de votre validation`,
          tone: "warn",
        });
        pushNotif({
          id: "travels-dir",
          moduleId: "travels",
          label: "Sorties scolaires",
          count: pending.length,
          href: travelsHome,
          detail:
            pending.length === 1
              ? "1 séjour en attente de votre validation"
              : `${pending.length} séjours en attente de votre validation`,
        });
      } else {
        pushShortcut({
          id: "travels",
          pillarId: "vie_scolaire",
          moduleId: "travels",
          href: travelsHome,
          label: "Sorties scolaires",
        });
      }
    } else {
      pushShortcut({
        id: "travels",
        pillarId: "vie_scolaire",
        moduleId: "travels",
        href: travelsHome,
        label: "Sorties scolaires",
      });
    }

    // Aperçu semaine home (agrégé) + détail sous-dashboard (une ligne par sortie)
    if (weekTrips.length > 0) {
      const titles = weekTrips
        .slice(0, 3)
        .map((t) => t.data?.title || "Sortie")
        .join(" · ");
      pushShortcut({
        id: "travels-week",
        pillarId: "vie_scolaire",
        moduleId: "travels",
        href: travelsHome,
        label: "Cette semaine",
        rich: true,
        badge: `${weekTrips.length} sortie${weekTrips.length > 1 ? "s" : ""}`,
        detail: titles + (weekTrips.length > 3 ? ` · +${weekTrips.length - 3}` : ""),
        // Info calendrier, pas une alerte à traiter.
        tone: "neutral",
      });

      for (const t of weekTrips.slice(0, 6)) {
        const rawDate = t.data?.startDate || t.data?.date || "";
        const when = rawDate
          ? new Date(rawDate).toLocaleDateString("fr-FR", {
              weekday: "short",
              day: "numeric",
              month: "short",
            })
          : "À venir";
        const isToday = todayTrips.some((x) => x.id === t.id);
        pushShortcut({
          id: `travels-up-${t.id}`,
          pillarId: "vie_scolaire",
          moduleId: "travels",
          href: travelsTripHref(roles, t.id, travelsHome),
          label: t.data?.title || "Sortie",
          rich: true,
          badge: isToday ? "Aujourd'hui" : when,
          detail: t.data?.etablissement || undefined,
          tone: isToday ? "action" : "info",
          pillarOnly: true,
        });
      }
    } else if (
      !shortcuts.some((s) => s.moduleId === "travels" && s.rich)
    ) {
      pushShortcut({
        id: "travels-empty",
        pillarId: "vie_scolaire",
        moduleId: "travels",
        href: travelsHome,
        label: "Aucune sortie à venir",
        rich: true,
        detail: "Pas de sortie prévue cette semaine",
        tone: "neutral",
        pillarOnly: true,
      });
    }
  }

  // —— Élèves : Internat ——
  if (has("internat")) {
    const internatHome = moduleHref("internat");
    pushShortcut({
      id: "internat",
      pillarId: "vie_scolaire",
      moduleId: "internat",
      href: internatHome,
      label: "Internat",
    });

    if (canSeeInternatRollCallSignal(roles)) {
      const showAppelSignal =
        internatRollCallStatus === "non_demarre" ||
        internatRollCallStatus === "en_cours" ||
        internatRollCallStatus === "attente_activite";

      if (showAppelSignal) {
        const isWaitingActivity = internatRollCallStatus === "attente_activite";
        pushShortcut({
          id: "internat-appel",
          pillarId: "vie_scolaire",
          moduleId: "internat",
          href: `${internatHome}?tab=appel`,
          label: "Appel du soir",
          rich: true,
          badge: isWaitingActivity
            ? "Attente activité"
            : internatRollCallStatus === "en_cours"
              ? "En cours"
              : "À faire",
          detail: isWaitingActivity
            ? "Appel prêt — envoi bloqué tant qu’un élève est en activité (normal, à mettre à jour à son retour)"
            : internatRollCallStatus === "en_cours"
              ? "Appel du soir en cours"
              : "Appel du soir non démarré",
          tone: isWaitingActivity ? "neutral" : "action",
        });
        pushNotif({
          id: "internat-appel",
          moduleId: "internat",
          label: isWaitingActivity ? "Appel — attente activité" : "Appel du soir",
          count: 1,
          href: `${internatHome}?tab=appel`,
          detail: isWaitingActivity
            ? "Pas d’urgence : dès le retour, passez Présent puis Finaliser & envoyer"
            : internatRollCallStatus === "en_cours"
              ? "Appel du soir en cours"
              : "Appel du soir non démarré",
        });
      } else if (internatRollCallStatus === "validee") {
        pushShortcut({
          id: "internat-ok",
          pillarId: "vie_scolaire",
          moduleId: "internat",
          href: internatHome,
          label: "Appel du soir",
          rich: true,
          badge: "Validé",
          detail: "Appel du soir déjà validé",
          tone: "neutral",
          pillarOnly: true,
        });
      }
    }
  }

  // —— Élèves : Stages ——
  if (has("stages")) {
    const stagesHome = moduleHref("stages");
    if (stagesPendingSignatures > 0) {
      pushShortcut({
        id: "stages-sign",
        pillarId: "vie_scolaire",
        moduleId: "stages",
        href: stagesHome,
        label: "Stages & conventions",
        rich: true,
        badge: `${stagesPendingSignatures} signature${stagesPendingSignatures > 1 ? "s" : ""}`,
        detail:
          stagesPendingSignatures === 1
            ? "1 signature stage à faire"
            : `${stagesPendingSignatures} signatures stages à faire`,
        tone: "warn",
      });
      pushNotif({
        id: "stages-sign",
        moduleId: "stages",
        label: "Stages & conventions",
        count: stagesPendingSignatures,
        href: stagesHome,
        detail:
          stagesPendingSignatures === 1
            ? "1 signature stage à faire"
            : `${stagesPendingSignatures} signatures stages à faire`,
      });
    } else {
      pushShortcut({
        id: "stages",
        pillarId: "vie_scolaire",
        moduleId: "stages",
        href: stagesHome,
        label: "Stages & conventions",
      });
      pushShortcut({
        id: "stages-ok",
        pillarId: "vie_scolaire",
        moduleId: "stages",
        href: stagesHome,
        label: "Signatures",
        rich: true,
        detail: "Aucune signature en attente",
        tone: "neutral",
        pillarOnly: true,
      });
    }
  }

  // —— Élèves : certificats (stables) ——
  if (has("certificates")) {
    pushShortcut({
      id: "certificates",
      pillarId: "vie_scolaire",
      moduleId: "certificates",
      href: moduleHref("certificates"),
      label: "Parcours & certificats",
    });
  }

  // —— Facturation familles ——
  if (has("facturation-familles")) {
    pushShortcut({
      id: "facturation-familles",
      pillarId: "compta_rh",
      moduleId: "facturation-familles",
      href: moduleHref("facturation-familles") || "/facturation",
      label: "Facturation familles",
      detail: "Tarifs, factures, encaissements",
      tone: "neutral",
    });
  }

  if (has("compta-etablissement")) {
    pushShortcut({
      id: "compta-etablissement",
      pillarId: "compta_rh",
      moduleId: "compta-etablissement",
      href: moduleHref("compta-etablissement") || "/compta",
      label: "Compta établissement",
      detail: "Caisse, banque, dépenses",
      tone: "neutral",
    });
  }

  if (has("paie-etablissement")) {
    pushShortcut({
      id: "paie-etablissement",
      pillarId: "compta_rh",
      moduleId: "paie-etablissement",
      href: moduleHref("paie-etablissement") || "/paie",
      label: "Paie établissement",
      detail: "Périodes et éléments",
      tone: "neutral",
    });
  }

  // —— RH : Absences ——
  if (has("rh") || has("mon-planning")) {
    if (has("mon-planning")) {
      pushShortcut({
        id: "mon-planning",
        pillarId: "compta_rh",
        moduleId: "mon-planning",
        href: "/mon-planning",
        label: "Mon planning",
      });
    }

    if (input.planningNow) {
      pushShortcut({
        id: "planning-now",
        pillarId: "compta_rh",
        moduleId: "mon-planning",
        href: "/mon-planning",
        label: input.planningNow.title,
        rich: true,
        detail: `${input.planningNow.detail} · ${input.planningNow.start}–${input.planningNow.end}`,
        tone: "neutral",
      });
    }

    if (has("rh")) {
      pushShortcut({
        id: "rh-mon-espace",
        pillarId: "compta_rh",
        moduleId: "rh",
        href: "/rh/moi",
        label: "Mon dossier RH",
      });
      pushShortcut({
        id: "rh-sst-registre",
        pillarId: "compta_rh",
        moduleId: "rh",
        href: "/rh?tab=dashboard&section=sst",
        label: "Registre SST",
        rich: sstEmargementPending,
        badge: sstEmargementPending ? "À signer" : undefined,
        detail: sstEmargementPending
          ? "Émargement annuel du registre santé et sécurité au travail"
          : "Registre santé et sécurité au travail",
        tone: sstEmargementPending ? "warn" : "neutral",
      });
      if (sstEmargementPending) {
        pushNotif({
          id: "rh-sst-emargement",
          moduleId: "rh",
          label: "Registre SST",
          count: 1,
          href: "/rh?tab=dashboard&section=sst",
          detail: "Émargement annuel à signer (registre santé et sécurité au travail)",
        });
      }
      if (canCreateHseDemand(roles)) {
        pushShortcut({
          id: "rh-demande-hse",
          pillarId: "compta_rh",
          moduleId: "demandes-hse",
          href: "/rh?tab=dashboard&section=hse",
          label: "Faire une demande de HSE",
        });
      }
    }

    if (
      has("rh") &&
      (canViewCalendar(roles) ||
        isDirectionRole(roles) ||
        viewerCanSeeProcessorQueue({ email, userId, roles }, absenceNotifications))
    ) {
      const flags = getRoleFlags(roles);
      const dirCtx = {
        establishments,
        userId,
        email,
        notifications: absenceNotifications,
      };
      let scoped = absences;
      let labelSingular = "personne absente";
      let labelPlural = "personnes absentes";

      if (flags.isCompta && !flags.isAdministratif && !flags.isEducation && !isDirectionRole(roles)) {
        scoped = absences.filter((a) => resolveAbsenceScope(a) === "ogec");
        labelSingular = "personnel (OGEC) absent";
        labelPlural = "personnels (OGEC) absents";
      } else if ((flags.isEducation || flags.isAdministratif) && !isDirectionRole(roles)) {
        scoped = absences.filter((a) => resolveAbsenceScope(a) === "professeur");
        labelSingular = "prof absent";
        labelPlural = "profs absents";
      }

      const count = canViewCalendar(roles) ? absencesToday(scoped).length : 0;
      const pendingManager = absences.filter((a) =>
        isAbsencePendingForManager(a, userId, roles, dirCtx),
      );
      const pendingProcessor = absences.filter(
        (a) =>
          isAbsencePendingForProcessor(a) &&
          viewerIsAbsenceProcessor(a, { email, userId, roles }, absenceNotifications, establishments),
      );

      const absenceQueueSlides: DashboardShortcutSlide[] = [];

      if (pendingManager.length > 0) {
        const firstName = personLabelFromAbsence(pendingManager[0]!);
        const more = pendingManager.length - 1;
        absenceQueueSlides.push({
          id: "absences-pending",
          label: "Absences à valider",
          badge: `${pendingManager.length} à valider`,
          count: pendingManager.length,
          href: "/rh?tab=dashboard&section=absences&view=a-traiter",
          detail:
            pendingManager.length === 1
              ? `${firstName} — demande d'autorisation en attente de la direction`
              : `${firstName} + ${more} autre${more > 1 ? "s" : ""} — autorisations en attente de la direction`,
        });
        pushNotif({
          id: "absences-pending",
          moduleId: "absences",
          label: "Absences à valider",
          count: pendingManager.length,
          href: "/rh?tab=dashboard&section=absences&view=a-traiter",
          detail:
            pendingManager.length === 1
              ? `${firstName} attend votre décision (direction)`
              : `${pendingManager.length} demandes d'autorisation en attente de votre décision`,
        });
      }

      if (pendingProcessor.length > 0) {
        const firstName = personLabelFromAbsence(pendingProcessor[0]!);
        const more = pendingProcessor.length - 1;
        absenceQueueSlides.push({
          id: "absences-admin-queue",
          label: "Dossiers à traiter",
          badge: `${pendingProcessor.length} à clôturer`,
          count: pendingProcessor.length,
          href: "/rh?tab=dashboard&section=absences&view=traitement",
          detail:
            pendingProcessor.length === 1
              ? `${firstName} — absence validée, à clôturer`
              : `${firstName} + ${more} autre${more > 1 ? "s" : ""} — à clôturer (RH / rectorat)`,
        });
        pushNotif({
          id: "absences-admin-queue",
          moduleId: "absences",
          label: "Dossiers à traiter",
          count: pendingProcessor.length,
          href: "/rh?tab=dashboard&section=absences&view=traitement",
          detail:
            pendingProcessor.length === 1
              ? `${firstName} — dossier validé à traiter`
              : `${pendingProcessor.length} dossiers validés à traiter (pièces, rectorat / RH)`,
        });
      }

      // Une seule tuile « Absences » : file à traiter + absents du jour fusionnés (pas de doublon).
      if (count > 0) {
        absenceQueueSlides.push({
          id: "absences-today",
          label:
            count === 1
              ? `1 ${labelSingular} aujourd'hui`
              : `${count} ${labelPlural} aujourd'hui`,
          count,
          href: "/rh?tab=dashboard&section=absences&view=calendrier",
          detail:
            count === 1
              ? `1 ${labelSingular} aujourd'hui`
              : `${count} ${labelPlural} aujourd'hui`,
        });
      }

      const actionSlides = absenceQueueSlides.filter((s) => s.id !== "absences-today");
      const todaySlide = absenceQueueSlides.find((s) => s.id === "absences-today");

      if (actionSlides.length > 0) {
        const totalQueue = actionSlides.reduce((sum, s) => sum + (s.count || 0), 0);
        const slides = todaySlide ? [...actionSlides, todaySlide] : actionSlides;
        pushShortcut({
          id: "absences-queue",
          pillarId: "compta_rh",
          moduleId: "absences",
          href: actionSlides[0]!.href || "/rh?tab=dashboard&section=absences",
          label: "Absences",
          rich: true,
          badge: `${totalQueue}`,
          detail: slides.map((s) => s.label).join(" · "),
          tone: "warn",
          slides,
        });
      } else if (todaySlide) {
        pushShortcut({
          id: "absences-today",
          pillarId: "compta_rh",
          moduleId: "absences",
          href: "/rh?tab=dashboard&section=absences&view=calendrier",
          label: "Absences",
          rich: true,
          detail: todaySlide.detail || todaySlide.label,
          tone: "neutral",
        });
      } else {
        pushShortcut({
          id: "absences",
          pillarId: "compta_rh",
          moduleId: "absences",
          href: "/rh?tab=dashboard&section=absences&view=calendrier",
          label: "Absences",
        });
      }
    } else if (has("rh")) {
      pushShortcut({
        id: "absences",
        pillarId: "compta_rh",
        moduleId: "absences",
        href: "/rh?tab=dashboard&section=absences",
        label: "Mes absences",
      });
    }

    if (has("rh")) {
      const ownMakeupNeeded = absences.filter(
        (a) =>
          (a.createdBy.userId === userId ||
            (email && a.createdBy.email?.toLowerCase() === email.toLowerCase())) &&
          needsMakeupSlotsFromStaff(a),
      );
      if (ownMakeupNeeded.length > 0) {
        pushShortcut({
          id: "absences-makeup-slots",
          pillarId: "compta_rh",
          moduleId: "absences",
          href: "/rh?tab=absences&view=se-declarer",
          label: "Créneaux de rattrapage",
          rich: true,
          badge:
            ownMakeupNeeded.length === 1
              ? "1 à indiquer"
              : `${ownMakeupNeeded.length} à indiquer`,
          detail:
            ownMakeupNeeded.length === 1
              ? "Indiquez quand vous comptez rattraper vos heures d’absence"
              : `Indiquez les créneaux de rattrapage pour ${ownMakeupNeeded.length} absences`,
          tone: "warn",
        });
        pushNotif({
          id: "absences-makeup-slots",
          moduleId: "absences",
          label: "Créneaux de rattrapage",
          count: ownMakeupNeeded.length,
          href: "/rh?tab=absences&view=se-declarer",
          detail:
            ownMakeupNeeded.length === 1
              ? "Complétez votre absence : quand rattrapez-vous vos heures ?"
              : `${ownMakeupNeeded.length} absences attendent vos créneaux de rattrapage`,
        });
      }
    }

    // HSE
    if (has("rh") && canAccessHseModule(roles)) {
      const hseFlags = getHseRoleFlags(roles);
      const isDir = hseFlags.isDirection;
      if (isDir) {
        const pending = hse.filter((h) => h.status === "EN_ATTENTE").length;
        if (pending > 0) {
          pushShortcut({
            id: "hse-pending",
            pillarId: "compta_rh",
            moduleId: "demandes-hse",
            href: "/rh?tab=dashboard&section=hse",
            label: "Demandes HSE",
            rich: true,
            badge: `${pending} à traiter`,
            detail:
              pending === 1
                ? "1 demande HSE à traiter"
                : `${pending} demandes HSE à traiter`,
            tone: "warn",
          });
          pushNotif({
            id: "hse-pending",
            moduleId: "demandes-hse",
            label: "Demandes HSE",
            count: pending,
            href: "/rh?tab=dashboard&section=hse",
            detail:
              pending === 1
                ? "1 demande HSE à traiter"
                : `${pending} demandes HSE à traiter`,
          });
        } else {
          pushShortcut({
            id: "hse",
            pillarId: "compta_rh",
            moduleId: "demandes-hse",
            href: "/rh?tab=dashboard&section=hse",
            label: "Demandes HSE",
          });
        }
      } else {
        pushShortcut({
          id: "hse",
          pillarId: "compta_rh",
          moduleId: "demandes-hse",
          href: "/rh?tab=dashboard&section=hse",
          label: "Mes demandes HSE",
        });
      }
    }

    // Mon espace reste le point d’entrée personnel ; le pilier ouvre aussi /rh.
  }

  // —— Services : Salles ——
  if (has("prof-room")) {
    const roomsHome = moduleHref("prof-room");
    const todayKey = calendarDateKeyParis();
    const nowLocal = parisNowLocalIso();
    const roomNameById = new Map(rooms.map((r) => [r.id, r.name]));
    const todayRes = reservations
      .filter((r) => {
        const startsAt = typeof r.startsAt === "string" ? r.startsAt : "";
        return (
          Boolean(startsAt) &&
          r.status !== "CANCELLED" &&
          startsAt.startsWith(todayKey) &&
          isOwnRoomReservation(r, userId, emailNorm, viewerNames)
        );
      })
      .sort((a, b) => String(a.startsAt || "").localeCompare(String(b.startsAt || "")));
    // Masquer les créneaux déjà terminés (ex. 8h30 une fois 10h30 passée).
    const activeToday = todayRes.filter((r) => nowLocal < reservationEndsAt(r));
    const liveNow = activeToday.filter((r) => isReservationLiveNow(r, nowLocal));

    if (liveNow.length > 0) {
      pushShortcut({
        id: "rooms-live",
        pillarId: "administratif",
        moduleId: "prof-room",
        href: roomsHome,
        label: "Réservation de salle",
        rich: true,
        badge: liveNow.length === 1 ? "En cours" : `${liveNow.length} en cours`,
        detail:
          liveNow.length === 1
            ? `${liveNow[0]!.roomName || roomNameById.get(liveNow[0]!.roomId) || "Salle"} · ${liveNow[0]!.subject || "Réservée"}`
            : `${liveNow.length} de vos salles en cours`,
        tone: "neutral",
        slides: liveNow.map((r) => {
          const name = r.roomName || roomNameById.get(r.roomId) || "Salle";
          const subject = (r.subject || "").trim();
          const klass = (r.className || "").trim();
          const colorRaw = subject
            ? roomSubjectColors[subject] ||
              roomSubjectColors[subject.toUpperCase()] ||
              Object.entries(roomSubjectColors).find(
                ([k]) => k.toLowerCase() === subject.toLowerCase(),
              )?.[1]
            : undefined;
          return {
            id: r.id,
            label: name,
            detail: [subject || "Réservée", klass ? `· ${klass}` : ""].filter(Boolean).join(" "),
            badge: slotTimeLabel(r.startsAt),
            colorHex: subjectColorToHex(colorRaw || "bg-slate-600 text-white"),
          };
        }),
      });
    } else if (activeToday.length === 1) {
      const r = activeToday[0]!;
      const name = r.roomName || roomNameById.get(r.roomId) || "Salle";
      pushShortcut({
        id: "rooms-today-one",
        pillarId: "administratif",
        moduleId: "prof-room",
        href: roomsHome,
        label: "Réservation de salle",
        rich: true,
        badge: slotTimeLabel(r.startsAt),
        detail: `${name}${r.subject ? ` · ${r.subject}` : ""}`,
        tone: "neutral",
      });
    } else if (activeToday.length > 1) {
      const next = activeToday[0]!;
      const name = next.roomName || roomNameById.get(next.roomId) || "Salle";
      pushShortcut({
        id: "rooms-today-many",
        pillarId: "administratif",
        moduleId: "prof-room",
        href: roomsHome,
        label: "Réservation de salle",
        rich: true,
        badge: `${activeToday.length} créneaux`,
        detail: `Prochain : ${name} · ${slotTimeLabel(next.startsAt)}`,
        tone: "neutral",
      });
    } else {
      pushShortcut({
        id: "rooms-empty",
        pillarId: "administratif",
        moduleId: "prof-room",
        href: roomsHome,
        label: "Réservation de salle",
        rich: true,
        detail: "Aucune réservation pour vous aujourd'hui",
        // Neutre = demi-tuile (pas pleine largeur) tout en gardant le détail.
        tone: "neutral",
      });
    }
  }

  // —— Services : Demande (une tuile — créer / suivre / file staff) ——
  if (has("requests-staff")) {
    const requestsHome = moduleHref("requests-staff");
    const claimedMine = requestsBoard.filter((r) => {
      if (r.status === "TERMINEE") return false;
      const c = r.assignedTo?.claimedBy;
      if (!c) return false;
      if (c.userId && c.userId === userId) return true;
      return emailNorm && normalizeRequestEmail(c.email || "") === emailNorm;
    });
    const unassigned = requestsBoard.filter((r) => !r.assignedTo?.claimedBy && r.status !== "TERMINEE");

    const requestSlides: DashboardShortcutSlide[] = [];

    if (claimedMine.length > 0) {
      const first = claimedMine[0]!;
      const who = first.requesterName?.trim();
      const topic = first.subject?.trim();
      requestSlides.push({
        id: "requests-claimed",
        label: claimedMine.length === 1 ? "1 attribuée" : `${claimedMine.length} attribuées`,
        badge: claimedMine.length === 1 ? "1 attribuée" : `${claimedMine.length} attribuées`,
        count: claimedMine.length,
        href: requestsHome,
        detail:
          claimedMine.length === 1
            ? [who ? `De ${who}` : "Demande attribuée", topic].filter(Boolean).join(" — ")
            : `${claimedMine.length} demandes vous ont été attribuées`,
      });
      pushNotif({
        id: "requests-claimed",
        moduleId: "requests-staff",
        label: "Demandes attribuées",
        count: claimedMine.length,
        href: requestsHome,
        detail:
          claimedMine.length === 1
            ? who
              ? `Demande de ${who} à traiter`
              : "1 demande vous a été attribuée"
            : `${claimedMine.length} demandes vous ont été attribuées`,
      });
    }
    if (unassigned.length > 0) {
      const first = unassigned[0]!;
      const who = first.requesterName?.trim();
      const topic = first.subject?.trim();
      requestSlides.push({
        id: "requests-pool",
        label: "File non assignée",
        badge: `${unassigned.length} non assignée${unassigned.length > 1 ? "s" : ""}`,
        count: unassigned.length,
        href: requestsHome,
        detail:
          unassigned.length === 1
            ? [who ? `${who}` : "1 demande", topic || "non assignée dans votre file"]
                .filter(Boolean)
                .join(" — ")
            : who
              ? `${who} + ${unassigned.length - 1} autre${unassigned.length > 2 ? "s" : ""} — file non assignée`
              : `${unassigned.length} demandes non assignées dans votre file`,
      });
      pushNotif({
        id: "requests-pool",
        moduleId: "requests-staff",
        label: "File demandes",
        count: unassigned.length,
        href: requestsHome,
        detail:
          unassigned.length === 1
            ? who
              ? `${who} — demande non assignée`
              : "1 demande non assignée dans votre file"
            : `${unassigned.length} demandes non assignées dans votre file`,
      });
    }

    if (requestSlides.length > 0) {
      const total = requestSlides.reduce((sum, s) => sum + (s.count || 0), 0);
      pushShortcut({
        id: "requests",
        pillarId: "administratif",
        moduleId: "requests-staff",
        href: requestSlides[0]!.href || requestsHome,
        label: "Demandes",
        rich: true,
        badge: `${total}`,
        detail: requestSlides.map((s) => s.detail || s.label).join(" · "),
        tone: claimedMine.length > 0 ? "action" : "warn",
        slides: requestSlides,
      });
    } else {
      pushShortcut({
        id: "requests",
        pillarId: "administratif",
        moduleId: "requests-staff",
        href: requestsHome,
        label: "Demandes",
      });
    }
  }

  // —— Services : Photocopies (une seule tuile, multi-signaux en tourniquet) ——
  {
    const photoHome = moduleHref("photocopies-couleur");
    const isOps =
      photocopiesOpsHandler || isPhotocopiesOpsHandler(email, photocopiesOpsEmails);
    const canSeePhoto = has("photocopies-couleur") || isOps;
    if (canSeePhoto) {
      const readyCount = photocopiesReadyForUser(userId, photocopies, [authUserId]);
      const pendingDirList = photocopiePendingForDirection(roles, photocopies, establishments);
      const pendingDir = pendingDirList.length;
      const opsPending = isOps ? photocopiesOpsPendingCount(photocopies) : 0;
      const canCreate = hasRole(roles, "professeur") || canCreatePhotocopiesDemand(roles);

      const photoSlides: DashboardShortcutSlide[] = [];

      if (isOps && opsPending > 0) {
        const first = photocopies.find((p) => p.status === "ACCEPTEE");
        const who = first?.createdBy?.name?.trim();
        photoSlides.push({
          id: "photocopies-ops-queue",
          label: "À imprimer",
          badge: `${opsPending} à faire`,
          count: opsPending,
          href: `${photoHome}#file-impression`,
          detail:
            opsPending === 1
              ? who
                ? `${who} a une demande à imprimer`
                : "1 demande de photocopies à imprimer"
              : who
                ? `${who} + ${opsPending - 1} autre${opsPending > 2 ? "s" : ""} — à imprimer`
                : `${opsPending} demandes de photocopies à imprimer`,
        });
        pushNotif({
          id: "photocopies-ops-queue",
          moduleId: "photocopies-couleur",
          label: "Photocopies à imprimer",
          count: opsPending,
          href: `${photoHome}#file-impression`,
          detail:
            opsPending === 1
              ? who
                ? `Demande validée de ${who}`
                : "1 photocopie à imprimer"
              : `${opsPending} photocopies à imprimer`,
        });
      }

      if (readyCount > 0) {
        photoSlides.push({
          id: "photocopies-ready",
          label: "Prêtes à retirer",
          badge: `${readyCount} prête${readyCount > 1 ? "s" : ""}`,
          count: readyCount,
          href: photoHome,
          detail:
            readyCount === 1
              ? "Votre demande de photocopies est prête à retirer"
              : `${readyCount} demandes de photocopies prêtes à retirer`,
        });
        pushNotif({
          id: "photocopies-ready",
          moduleId: "photocopies-couleur",
          label: "Photocopies prêtes",
          count: readyCount,
          href: photoHome,
          detail:
            readyCount === 1
              ? "Votre demande de photocopies est prête"
              : `${readyCount} demandes de photocopies sont prêtes`,
        });
      }

      if (pendingDir > 0) {
        const first = pendingDirList[0]!;
        const who = first.createdBy?.name?.trim();
        photoSlides.push({
          id: "photo-dir",
          label: "À valider",
          badge: `${pendingDir} à traiter`,
          count: pendingDir,
          href: photoHome,
          detail:
            pendingDir === 1
              ? who
                ? `${who} a fait une demande à valider`
                : "1 photocopie à valider"
              : who
                ? `${who} + ${pendingDir - 1} autre${pendingDir > 2 ? "s" : ""} — à valider`
                : `${pendingDir} photocopies à valider`,
        });
        pushNotif({
          id: "photo-dir",
          moduleId: "photocopies-couleur",
          label: "Photocopies",
          count: pendingDir,
          href: photoHome,
          detail:
            pendingDir === 1
              ? who
                ? `Demande de ${who} à valider`
                : "1 photocopie à valider"
              : `${pendingDir} photocopies à valider`,
        });
      }

      if (photoSlides.length > 0) {
        const totalPhoto = photoSlides.reduce((sum, s) => sum + (s.count || 0), 0);
        pushShortcut({
          id: "photocopies-couleur",
          pillarId: "services",
          moduleId: "photocopies-couleur",
          href: photoSlides[0]!.href || photoHome,
          label: "Photocopies",
          rich: true,
          badge: `${totalPhoto}`,
          detail: photoSlides.map((s) => s.label).join(" · "),
          tone: "warn",
          slides: photoSlides,
        });
      } else if (isOps || canCreate) {
        pushShortcut({
          id: "photocopies-couleur",
          pillarId: "services",
          moduleId: "photocopies-couleur",
          href: isOps ? `${photoHome}#file-impression` : photoHome,
          label: "Photocopies",
          rich: true,
          detail: isOps
            ? "File d'impression — rien en attente"
            : "Demander une impression (N&B ou couleur)",
          tone: "neutral",
        });
      }
    }
  }

  // —— Services : Cloud / dossiers partagés ——
  if (has("documents") && unseenSharedFolders.length > 0) {
    const docsHome = moduleHref("documents");
    for (const share of unseenSharedFolders) {
      pushNotif({
        id: `documents-share-${share.id}`,
        moduleId: "documents",
        label: "Dossier partagé",
        count: 1,
        href: `${docsHome}?shareId=${encodeURIComponent(share.id)}`,
        detail: `On vous a partagé « ${share.name} »`,
      });
    }
  }

  // —— Services : stables ——
  const stableServices: Array<{ moduleId: string; label: string; detail?: string }> = [
    { moduleId: "domain-planning", label: "Enseignements transversaux" },
    { moduleId: "documents", label: "Cloud personnel" },
    {
      moduleId: "qrcreator",
      label: "QR Code",
      detail: "Créer un QR code avec le logo de l'établissement",
    },
    {
      moduleId: "masques-telephones",
      label: "Masques téléphones",
      detail: "Masques nominatifs des boîtes à téléphones",
    },
    { moduleId: "channels", label: "Salons", detail: "Via la messagerie" },
    { moduleId: "assistance", label: "Assistance" },
  ];
  for (const s of stableServices) {
    if (!has(s.moduleId)) continue;
    pushShortcut({
      id: s.moduleId,
      pillarId: "services",
      moduleId: s.moduleId,
      href: moduleHref(s.moduleId),
      label: s.label,
      ...(s.detail
        ? { rich: true as const, detail: s.detail, tone: "neutral" as const }
        : {}),
    });
  }

  // —— Dossier élève avant notes / santé ——
  if (has("eleve-dossier")) {
    const accompagnementCount = unseenAccompagnementAlerts.length;
    if (accompagnementCount > 0) {
      const first = unseenAccompagnementAlerts[0]!;
      const href =
        accompagnementCount === 1
          ? `/eleves/dossier/${encodeURIComponent(first.eleveId)}`
          : moduleHref("eleve-dossier");
      pushShortcut({
        id: "eleve-dossier",
        pillarId: moduleIdToPillarId("eleve-dossier") ?? "administratif",
        moduleId: "eleve-dossier",
        href,
        label: "Dossiers élèves",
        rich: true,
        badge: String(accompagnementCount),
        detail:
          accompagnementCount === 1
            ? first.detail
            : `${accompagnementCount} dispositifs d’accompagnement ajoutés`,
        tone: "info",
      });
      for (const alert of unseenAccompagnementAlerts.slice(0, 8)) {
        pushNotif({
          id: `eleve-accompagnement-${alert.documentId}`,
          moduleId: "eleve-dossier",
          label: alert.kind.toUpperCase(),
          count: 1,
          href: `/eleves/dossier/${encodeURIComponent(alert.eleveId)}`,
          detail: alert.detail,
        });
      }
      if (accompagnementCount > 8) {
        pushNotif({
          id: "eleve-accompagnement-more",
          moduleId: "eleve-dossier",
          label: "Accompagnements",
          count: accompagnementCount - 8,
          href: moduleHref("eleve-dossier"),
          detail: `${accompagnementCount - 8} autre(s) dispositif(s) à consulter`,
        });
      }
    } else {
      pushShortcut({
        id: "eleve-dossier",
        pillarId: moduleIdToPillarId("eleve-dossier") ?? "administratif",
        moduleId: "eleve-dossier",
        href: moduleHref("eleve-dossier"),
        label: "Dossiers élèves",
      });
    }
  }
  if (has("notes")) {
    pushShortcut({
      id: "notes",
      pillarId: "administratif",
      moduleId: "notes",
      href: moduleHref("notes"),
      label: "Notes & bulletins",
    });
  }
  // Signaux VS présence / absences élèves → absorbés dans la tuile « Absences » plus bas.
  {
    const vsJustifCount = ENABLE_VS_ABSENCE_DASHBOARD_NOTIFS ? vsAbsencesJustifFamille : 0;
    const vsATraiterCount = ENABLE_VS_ABSENCE_DASHBOARD_NOTIFS ? vsAbsencesATraiter : 0;
    const vsAppelsCount = ENABLE_VS_APPELS_MANQUANTS_DASHBOARD_NOTIFS ? vsAppelsManquants : 0;
    if (ENABLE_VS_APPELS_MANQUANTS_DASHBOARD_NOTIFS && has("vs-appels") && vsAppelsCount > 0) {
      pushNotif({
        id: "vs-appels-manquants",
        moduleId: "accueil-absences",
        label: "Appels manquants",
        count: vsAppelsCount,
        href: `${moduleHref("vs-appels")}?tab=appel`,
        detail: "Créneaux commencés sans appel clôturé",
      });
    }
    // Un seul signal : les justificatifs famille sont un sous-ensemble des absences à traiter
    // (statut a_traiter + motif saisi). Deux notifs séparées comptaient les mêmes absences
    // deux fois dans la barre de gauche (ex. 11 absences → 22), alors que la tuile affiche 11.
    const vsAbsencesCount = Math.max(vsATraiterCount, vsJustifCount);
    if (ENABLE_VS_ABSENCE_DASHBOARD_NOTIFS && has("vs-absences") && vsAbsencesCount > 0) {
      pushNotif({
        id: "vs-absences-a-traiter",
        moduleId: "accueil-absences",
        label: "Absences à traiter",
        count: vsAbsencesCount,
        href:
          vsJustifCount > 0
            ? `${moduleHref("vs-absences")}&filtre=justif_famille`
            : moduleHref("vs-absences"),
        detail:
          vsJustifCount > 0
            ? `dont ${vsJustifCount} justificatif(s) famille à valider`
            : "Justificatifs et relances familles",
      });
    }
  }
  if (ENABLE_VS_WIP_DASHBOARD_SHORTCUTS && has("vs-sanctions")) {
    if (vsSanctionsAujourdhui > 0) {
      pushShortcut({
        id: "vs-sanctions",
        pillarId: "vie_scolaire",
        moduleId: "vs-sanctions",
        href: moduleHref("vs-sanctions"),
        label: "Sanctions",
        rich: true,
        detail: `${vsSanctionsAujourdhui} sanction(s) enregistrée(s) aujourd'hui`,
        badge: String(vsSanctionsAujourdhui),
        tone: "warn",
      });
      pushNotif({
        id: "vs-sanctions-aujourdhui",
        moduleId: "vs-sanctions",
        label: "Sanctions du jour",
        count: vsSanctionsAujourdhui,
        href: moduleHref("vs-sanctions"),
        detail: "Incidents et sanctions enregistrés aujourd'hui",
      });
    } else {
      pushShortcut({
        id: "vs-sanctions",
        pillarId: "vie_scolaire",
        moduleId: "vs-sanctions",
        href: moduleHref("vs-sanctions"),
        label: "Sanctions",
      });
    }
  }
  if (ENABLE_VS_WIP_DASHBOARD_SHORTCUTS && has("vs-carnet")) {
    if (vsCarnetNonSignees > 0) {
      pushShortcut({
        id: "vs-carnet",
        pillarId: "vie_scolaire",
        moduleId: "vs-carnet",
        href: moduleHref("vs-carnet"),
        label: "Carnet",
        rich: true,
        detail: `${vsCarnetNonSignees} entrée(s) en attente de signature famille`,
        badge: String(vsCarnetNonSignees),
        tone: "warn",
      });
      pushNotif({
        id: "vs-carnet-non-signees",
        moduleId: "vs-carnet",
        label: "Carnet non signé",
        count: vsCarnetNonSignees,
        href: moduleHref("vs-carnet"),
        detail: "Entrées en attente d'accusé famille",
      });
    } else {
      pushShortcut({
        id: "vs-carnet",
        pillarId: "vie_scolaire",
        moduleId: "vs-carnet",
        href: moduleHref("vs-carnet"),
        label: "Carnet",
      });
    }
  }
  if (
    has("accueil-absences") ||
    has("absences-accueil-consultation") ||
    has("vs-appels") ||
    has("vs-absences")
  ) {
    const vsJustifCount = ENABLE_VS_ABSENCE_DASHBOARD_NOTIFS ? vsAbsencesJustifFamille : 0;
    const vsATraiterCount = ENABLE_VS_ABSENCE_DASHBOARD_NOTIFS ? vsAbsencesATraiter : 0;
    const vsAppelsCount = ENABLE_VS_APPELS_MANQUANTS_DASHBOARD_NOTIFS ? vsAppelsManquants : 0;

    const absenceViews: DashboardShortcutSlide[] = [];
    if (has("accueil-absences")) {
      absenceViews.push({
        id: "accueil-absences-declare",
        label: "Déclarer",
        detail: "Absence au standard",
        href: `${moduleHref("accueil-absences")}?tab=declarer`,
      });
    }
    if (has("absences-accueil-consultation")) {
      absenceViews.push({
        id: "accueil-absences-consult",
        label: "Consulter",
        detail: "Saisies accueil du jour",
        href: `${moduleHref("accueil-absences")}?tab=consulter`,
      });
    }
    // Appels en classe : onglet du module Absences dès que le module est accessible.
    if (has("vs-appels")) {
      absenceViews.push({
        id: "vs-appels-presence",
        label: "Appels",
        detail:
          vsAppelsCount > 0
            ? `${vsAppelsCount} appel(s) manquant(s)`
            : "Présence & appels de classe",
        href: `${moduleHref("accueil-absences")}?tab=appels`,
        count: vsAppelsCount > 0 ? vsAppelsCount : undefined,
        badge: vsAppelsCount > 0 ? String(vsAppelsCount) : undefined,
      });
    }
    if (ENABLE_VS_WIP_DASHBOARD_SHORTCUTS && has("vs-absences")) {
      const vsCount = Math.max(vsJustifCount, vsATraiterCount);
      absenceViews.push({
        id: "vs-absences-eleves",
        label: "Absences élèves",
        detail:
          vsJustifCount > 0
            ? `${vsJustifCount} justificatif(s) famille`
            : vsATraiterCount > 0
              ? `${vsATraiterCount} absence(s) à traiter`
              : "Justificatifs & relances",
        href:
          vsJustifCount > 0
            ? `${moduleHref("vs-absences")}&filtre=justif_famille`
            : moduleHref("vs-absences"),
        count: vsCount > 0 ? vsCount : undefined,
        badge: vsCount > 0 ? String(vsCount) : undefined,
      });
    }

    const warnSlides = absenceViews.filter((s) => (s.count || 0) > 0);
    const moduleId = has("accueil-absences")
      ? "accueil-absences"
      : has("absences-accueil-consultation")
        ? "absences-accueil-consultation"
        : has("vs-appels")
          ? "vs-appels"
          : "vs-absences";

    // Une seule vue → libellé métier + lien direct (ex. accueil = déclaration seule).
    if (absenceViews.length === 1 && warnSlides.length === 0) {
      const only = absenceViews[0]!;
      const tileLabel =
        only.id === "accueil-absences-declare"
          ? "Absence déclarée à l'accueil"
          : only.id === "accueil-absences-consult"
            ? "Absences déclarées à l'accueil"
            : "Absences";
      pushShortcut({
        id: "vs-absences-accueil",
        pillarId: "vie_scolaire",
        moduleId,
        href: only.href || moduleHref("accueil-absences"),
        label: tileLabel,
        emoji: "☎️",
        detail:
          only.id === "accueil-absences-declare"
            ? "Déclarer une absence au standard"
            : only.id === "accueil-absences-consult"
              ? "Consulter les saisies du jour"
              : only.detail,
      });
    } else if (warnSlides.length > 0) {
      // Signaux à traiter : carrousel avec pastilles qui tournent.
      pushShortcut({
        id: "vs-absences-accueil",
        pillarId: "vie_scolaire",
        moduleId,
        href: warnSlides[0]!.href || moduleHref("accueil-absences"),
        label: "Absences",
        emoji: "☎️",
        rich: true,
        detail: warnSlides.map((v) => v.label).join(" · "),
        badge: String(warnSlides.reduce((n, s) => n + (s.count || 0), 0)),
        tone: "warn",
        slides: warnSlides,
      });
    } else if (absenceViews.length > 1) {
      // Plusieurs vues : une tuile → module Absences (onglets selon droits).
      pushShortcut({
        id: "vs-absences-accueil",
        pillarId: "vie_scolaire",
        moduleId,
        href: moduleHref("accueil-absences"),
        label: "Absences",
        emoji: "☎️",
        rich: true,
        detail: absenceViews.map((v) => v.label).join(" · "),
        tone: "neutral",
      });
    }
  }
  if (has("vs-calendrier")) {
    pushShortcut({
      id: "vs-calendrier",
      pillarId: "vie_scolaire",
      moduleId: "vs-calendrier",
      href: moduleHref("vs-calendrier"),
      label: "Calendrier & EDT",
    });
  }
  if (has("sante")) {
    pushShortcut({
      id: "sante",
      pillarId: "sante",
      moduleId: "sante",
      href: moduleHref("sante"),
      label: "Espace santé",
    });
  }

  // —— Établissement : stables ——
  const stableEtab: Array<{ moduleId: string; label: string; detail?: string }> = [
    { moduleId: "organigramme", label: "Annuaire de l'établissement" },
    { moduleId: "evenements", label: "Événements" },
    {
      moduleId: "accueil-portes-ouvertes",
      label: "Portes ouvertes",
      detail: "Planning du jour · Paramétrage",
    },
    {
      moduleId: "communication",
      label: "Communication",
      detail: "Documents familles · Simulateur tarifs",
    },
    {
      moduleId: "admin-settings",
      label: "Paramètres",
      detail: "Utilisateurs, établissement, liste des élèves",
    },
    { moduleId: "conformite-rgpd", label: "Conformité RGPD" },
    { moduleId: "chatbot-knowledge", label: "Brain AI" },
  ];
  for (const s of stableEtab) {
    if (!has(s.moduleId)) continue;
    pushShortcut({
      id: s.moduleId,
      pillarId: "etablissement",
      moduleId: s.moduleId,
      href: moduleHref(s.moduleId),
      label: s.label,
      ...(s.detail
        ? { rich: true as const, detail: s.detail, tone: "neutral" as const }
        : {}),
    });
  }

  const news = buildTodayNewsFromWeekSheet(weekSheet);

  const remapped = shortcuts.map((s) => ({
    ...s,
    pillarId: moduleIdToPillarId(s.moduleId) ?? s.pillarId,
  }));

  return {
    shortcuts: remapped.filter((s) => s.id !== "vs-presence"),
    todayNews: news.items,
    hasCurrentWeek: news.hasCurrentWeek,
    notifications,
    anneeScolaireLabel,
  };
}

function dayLabelFr(dayKey: WeekDayKey): string {
  return WEEK_DAYS.find((d) => d.key === dayKey)?.label ?? dayKey;
}
