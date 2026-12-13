import { getJson, putJson } from "@/app/lib/s3-storage";
import { listJsonRecordIdsInDir } from "@/app/lib/ent-json-postgres";
import { INTERNAT_ROSTER_KEY, type InternatRosterFile } from "@/app/lib/internat-import";
import {
  INTERNAT_S3,
  emptyRollCall,
  type InternatActivity,
  type InternatAlert,
  type InternatIncident,
  type InternatJournalEntry,
  type InternatMessage,
  type InternatModuleConfig,
  type InternatOuting,
  type InternatOutingIndexEntry,
  type InternatRollCall,
  type InternatRollCallPeriod,
  type InternatBuilding,
  type InternatRoom,
  type InternatStudent,
  type InternatStudyGroup,
  type InternatSupervisorShift,
} from "@/app/lib/internat-types";
import { outingIndexEntry } from "@/app/lib/internat-outing";
import { resolveCurrentEtablissementId } from "@/app/lib/ent-core-db";
import { valkeyCached, valkeyDel } from "@/app/lib/valkey";
import { VALKEY_TTL, valkeyKeyInternatIncidents, valkeyKeyInternatStudents } from "@/app/lib/valkey-keys";

function rollCallKey(date: string, period: InternatRollCallPeriod = "soir") {
  const suffix = period === "matin" ? "-matin" : "";
  return `${INTERNAT_S3.rollCallPrefix}${date}${suffix}.json`;
}

function parseRollCallKey(filename: string): { date: string; period: InternatRollCallPeriod } | null {
  const base = filename.replace(/\.json$/, "");
  if (/^\d{4}-\d{2}-\d{2}-matin$/.test(base)) {
    return { date: base.replace(/-matin$/, ""), period: "matin" };
  }
  if (/^\d{4}-\d{2}-\d{2}$/.test(base)) {
    return { date: base, period: "soir" };
  }
  return null;
}

function alertKey(id: string) {
  return `${INTERNAT_S3.alertsPrefix}${id}.json`;
}

export async function getInternatRoster(): Promise<InternatRosterFile | null> {
  const hit = await getJson<InternatRosterFile>(INTERNAT_ROSTER_KEY);
  return hit?.data || null;
}

export async function saveInternatRoster(roster: InternatRosterFile) {
  await putJson(INTERNAT_ROSTER_KEY, roster);
}

const INTERNAT_MEM_CACHE_MS = 45_000;
const roomsCacheByTenant = new Map<string, { at: number; data: InternatRoom[] }>();
const studentsCacheByTenant = new Map<string, { at: number; data: InternatStudent[] }>();

async function internatCacheKey(): Promise<string> {
  const etabId = await resolveCurrentEtablissementId().catch(() => null);
  if (etabId) return `etab:${etabId}`;
  const { resolveCacheTenantSlug } = await import("@/app/lib/cache-tenant-key");
  return `slug:${await resolveCacheTenantSlug()}`;
}

export async function getInternatRooms(): Promise<InternatRoom[]> {
  const key = await internatCacheKey();
  const hitMem = roomsCacheByTenant.get(key);
  if (hitMem && Date.now() - hitMem.at < INTERNAT_MEM_CACHE_MS) {
    return hitMem.data;
  }
  const hit = await getJson<InternatRoom[]>(INTERNAT_S3.rooms);
  const data = Array.isArray(hit?.data) ? hit.data : [];
  roomsCacheByTenant.set(key, { at: Date.now(), data });
  return data;
}

export async function saveInternatRooms(rooms: InternatRoom[]) {
  await putJson(INTERNAT_S3.rooms, rooms);
  const key = await internatCacheKey();
  roomsCacheByTenant.set(key, { at: Date.now(), data: rooms });
}

export async function getInternatBuildings(): Promise<InternatBuilding[]> {
  const hit = await getJson<InternatBuilding[]>(INTERNAT_S3.buildings);
  return Array.isArray(hit?.data) ? hit.data : [];
}

export async function saveInternatBuildings(buildings: InternatBuilding[]) {
  await putJson(INTERNAT_S3.buildings, buildings);
}

export async function getInternatStudents(): Promise<InternatStudent[]> {
  const key = await internatCacheKey();
  const hitMem = studentsCacheByTenant.get(key);
  if (hitMem && Date.now() - hitMem.at < INTERNAT_MEM_CACHE_MS) {
    return hitMem.data;
  }
  const etabId = await resolveCurrentEtablissementId().catch(() => null);
  const loadFromS3 = async () => {
    const hit = await getJson<InternatStudent[]>(INTERNAT_S3.students);
    return Array.isArray(hit?.data) ? hit.data : [];
  };
  const data = etabId
    ? await valkeyCached({
        key: valkeyKeyInternatStudents(etabId),
        ttlSeconds: VALKEY_TTL.internatStudents,
        loader: loadFromS3,
      })
    : await loadFromS3();
  studentsCacheByTenant.set(key, { at: Date.now(), data });
  return data;
}

export async function saveInternatStudents(students: InternatStudent[]) {
  const { dedupeInternatStudents } = await import("@/app/lib/internat-dedupe");
  let photoS3KeyByStudentId: Map<string, string> | undefined;
  try {
    const { photoS3KeysForInternatStudents, aliasPhotoIndexAfterInternatMerge } = await import(
      "@/app/lib/eleve-photos"
    );
    photoS3KeyByStudentId = await photoS3KeysForInternatStudents(students);
    const deduped = dedupeInternatStudents(students, {
      by: "systeme:save",
      at: new Date().toISOString(),
      photoS3KeyByStudentId,
    });
    if (deduped.mergedGroups > 0) {
      await aliasPhotoIndexAfterInternatMerge({
        mergeTraces: deduped.mergeTraces,
        photoS3KeyByStudentId,
      }).catch((e) => console.warn("[internat-storage] alias photos", e));
    }
    await putJson(INTERNAT_S3.students, deduped.students);
    const key = await internatCacheKey();
    studentsCacheByTenant.set(key, { at: Date.now(), data: deduped.students });
    const etabId = await resolveCurrentEtablissementId().catch(() => null);
    if (etabId) await valkeyDel(valkeyKeyInternatStudents(etabId));
    return;
  } catch (e) {
    console.warn("[internat-storage] dedupe photo-aware fallback", e);
  }
  const { students: clean } = dedupeInternatStudents(students, {
    by: "systeme:save",
    at: new Date().toISOString(),
  });
  await putJson(INTERNAT_S3.students, clean);
  const key = await internatCacheKey();
  studentsCacheByTenant.set(key, { at: Date.now(), data: clean });
  const etabId = await resolveCurrentEtablissementId().catch(() => null);
  if (etabId) await valkeyDel(valkeyKeyInternatStudents(etabId));
}

export async function getInternatActivities(): Promise<InternatActivity[]> {
  const hit = await getJson<InternatActivity[]>(INTERNAT_S3.activities);
  return Array.isArray(hit?.data) ? hit.data : [];
}

export async function saveInternatActivities(activities: InternatActivity[]) {
  await putJson(INTERNAT_S3.activities, activities);
}

export async function getInternatRollCall(
  date: string,
  period: InternatRollCallPeriod = "soir",
): Promise<InternatRollCall> {
  const hit = await getJson<InternatRollCall>(rollCallKey(date, period));
  const base = emptyRollCall(date, period);
  if (!hit?.data || typeof hit.data !== "object") return base;
  const raw = hit.data;
  return {
    ...base,
    ...raw,
    date: String(raw.date || date),
    period: raw.period === "matin" ? "matin" : period,
    boys: {
      completed: !!raw.boys?.completed,
      completedBy: raw.boys?.completedBy,
      completedAt: raw.boys?.completedAt,
      marks: raw.boys?.marks && typeof raw.boys.marks === "object" ? raw.boys.marks : {},
      markMeta: raw.boys?.markMeta,
    },
    girls: {
      completed: !!raw.girls?.completed,
      completedBy: raw.girls?.completedBy,
      completedAt: raw.girls?.completedAt,
      marks: raw.girls?.marks && typeof raw.girls.marks === "object" ? raw.girls.marks : {},
      markMeta: raw.girls?.markMeta,
    },
  };
}

export async function saveInternatRollCall(rollCall: InternatRollCall) {
  const period = rollCall.period || "soir";
  await putJson(rollCallKey(rollCall.date, period), { ...rollCall, period });
}

async function listInternatRollCallDates(): Promise<Array<{ date: string; period: InternatRollCallPeriod }>> {
  // Les appels sont écrits en Postgres par putJson : les lister là, pas dans S3 (vide).
  const names = await listJsonRecordIdsInDir(INTERNAT_S3.rollCallPrefix);
  return names
    .map((name) => parseRollCallKey(name))
    .filter((x): x is { date: string; period: InternatRollCallPeriod } => !!x)
    .sort((a, b) => b.date.localeCompare(a.date) || (a.period === "matin" ? 1 : 0) - (b.period === "matin" ? 1 : 0));
}

/**
 * Lit les appels dans l'ordre donné, par petits paquets en parallèle
 * (auparavant un par un : jusqu'à 60 lectures en série pour les statistiques).
 * Paquet limité pour ne pas accaparer le pool de connexions.
 */
async function* readRollCallsInOrder(
  entries: Array<{ date: string; period: InternatRollCallPeriod }>,
  chunkSize = 4,
): AsyncGenerator<{ date: string; period: InternatRollCallPeriod; rc: InternatRollCall }> {
  for (let i = 0; i < entries.length; i += chunkSize) {
    const chunk = entries.slice(i, i + chunkSize);
    const rcs = await Promise.all(chunk.map((e) => getInternatRollCall(e.date, e.period)));
    for (let j = 0; j < chunk.length; j++) {
      yield { date: chunk[j].date, period: chunk[j].period, rc: rcs[j] };
    }
  }
}

export async function listValidatedRollCalls(limit = 30, period?: InternatRollCallPeriod): Promise<InternatRollCall[]> {
  const entries = (await listInternatRollCallDates())
    .filter((e) => !period || e.period === period)
    .slice(0, limit * 2);
  const out: InternatRollCall[] = [];
  for await (const { rc } of readRollCallsInOrder(entries)) {
    if (rc.status === "validee") out.push(rc);
    if (out.length >= limit) break;
  }
  return out;
}

export async function listRollCallHistory(params: {
  from?: string;
  to?: string;
  studentId?: string;
  period?: InternatRollCallPeriod;
  limit?: number;
  /** Inclut aussi les appels pointés mais pas encore validés (fiche d'un interne). */
  includePending?: boolean;
}) {
  const limit = params.limit ?? 60;
  const entries = await listInternatRollCallDates();
  const filtered = entries.filter((e) => {
    if (params.period && e.period !== params.period) return false;
    if (params.from && e.date < params.from) return false;
    if (params.to && e.date > params.to) return false;
    return true;
  });

  const out: Array<{
    date: string;
    period: InternatRollCallPeriod;
    status: InternatRollCall["status"];
    validatedAt?: string;
    validatedBy?: string;
    marks: Array<{ studentId: string; mark: string; note?: string }>;
  }> = [];

  for await (const { date, period, rc } of readRollCallsInOrder(filtered)) {
    if (out.length >= limit) break;
    if (rc.status !== "validee" && !params.includePending) continue;
    const marks: Array<{ studentId: string; mark: string; note?: string }> = [];
    for (const section of [rc.boys, rc.girls]) {
      for (const [studentId, mark] of Object.entries(section.marks)) {
        marks.push({ studentId, mark, note: section.markMeta?.[studentId]?.note });
      }
    }
    const scoped =
      params.studentId ? marks.filter((m) => m.studentId === params.studentId) : marks;
    if (scoped.length === 0 && (params.studentId || rc.status !== "validee")) continue;
    out.push({
      date,
      period,
      status: rc.status,
      validatedAt: rc.validatedAt,
      validatedBy: rc.validatedBy,
      marks: scoped,
    });
  }
  return out;
}

export async function saveInternatAlert(alert: InternatAlert) {
  await putJson(alertKey(alert.id), alert);
}

export async function listInternatAlerts(limit = 50): Promise<InternatAlert[]> {
  // Alertes écrites en Postgres par putJson : les lister là, pas dans S3.
  const names = (await listJsonRecordIdsInDir(INTERNAT_S3.alertsPrefix))
    .sort()
    .reverse()
    .slice(0, limit);
  const out: InternatAlert[] = [];
  for (const name of names) {
    const hit = await getJson<InternatAlert>(`${INTERNAT_S3.alertsPrefix}${name}.json`);
    if (hit?.data) out.push(hit.data);
  }
  return out;
}

async function getInternatModuleConfig(): Promise<InternatModuleConfig> {
  const hit = await getJson<InternatModuleConfig>(INTERNAT_S3.moduleConfig);
  return hit?.data || { rollCallDeadlineHour: 22, weeklySummaryEnabled: true };
}

async function saveInternatModuleConfig(config: InternatModuleConfig) {
  await putJson(INTERNAT_S3.moduleConfig, config);
}

function outingKey(id: string) {
  return `${INTERNAT_S3.outingsPrefix}${id}.json`;
}

async function getInternatOutingsIndex(): Promise<InternatOutingIndexEntry[]> {
  const hit = await getJson<InternatOutingIndexEntry[]>(INTERNAT_S3.outingsIndex);
  return Array.isArray(hit?.data) ? hit.data : [];
}

async function saveInternatOutingsIndex(entries: InternatOutingIndexEntry[]) {
  const sorted = [...entries].sort((a, b) => b.outingDate.localeCompare(a.outingDate) || b.createdAt.localeCompare(a.createdAt));
  await putJson(INTERNAT_S3.outingsIndex, sorted);
}

export async function getInternatOuting(id: string): Promise<InternatOuting | null> {
  const hit = await getJson<InternatOuting>(outingKey(id));
  return hit?.data || null;
}

export async function saveInternatOuting(outing: InternatOuting) {
  await putJson(outingKey(outing.id), outing);
  const index = await getInternatOutingsIndex();
  const entry = outingIndexEntry(outing);
  const idx = index.findIndex((e) => e.id === outing.id);
  if (idx >= 0) index[idx] = entry;
  else index.push(entry);
  await saveInternatOutingsIndex(index);
}

export async function listInternatOutings(limit = 100): Promise<InternatOuting[]> {
  const index = (await getInternatOutingsIndex()).slice(0, limit);
  const out: InternatOuting[] = [];
  for (const e of index) {
    const o = await getInternatOuting(e.id);
    if (o) out.push(o);
  }
  return out;
}

/** NJ-22 : un lien de décision n'est plus valable le lendemain de la date de sortie. */
export function isOutingTokenExpired(outingDate: string, now: Date = new Date()): boolean {
  const d = new Date(`${String(outingDate).slice(0, 10)}T23:59:59Z`);
  if (Number.isNaN(d.getTime())) return false; // date illisible : on ne bloque pas
  return now.getTime() > d.getTime() + 24 * 60 * 60 * 1000;
}

export async function findOutingByToken(token: string): Promise<InternatOuting | null> {
  if (!token) return null;
  const outings = await listInternatOutings(200);
  for (const outing of outings) {
    if (outing.status === "cancelled") continue;
    if (isOutingTokenExpired(outing.outingDate)) continue;
    if (outing.directionDecisions.some((d) => d.token === token)) return outing;
    if (outing.participants.some((p) => p.parentToken === token)) return outing;
  }
  return null;
}

export function countStudentsInRoom(students: InternatStudent[], roomId: string) {
  return students.filter((s) => s.actif && s.roomId === roomId).length;
}

export function validateRoomCapacity(
  students: InternatStudent[],
  rooms: InternatRoom[],
  studentId: string,
  roomId: string | null | undefined,
) {
  if (!roomId) return { ok: true as const };
  const room = rooms.find((r) => r.id === roomId);
  if (!room) return { ok: false as const, error: "Chambre introuvable." };
  const others = students.filter((s) => s.actif && s.roomId === roomId && s.id !== studentId).length;
  if (others >= room.capacity) {
    return { ok: false as const, error: `La chambre ${room.label} est pleine (${room.capacity} places).` };
  }
  return { ok: true as const };
}

export async function getInternatStudyGroups(): Promise<InternatStudyGroup[]> {
  const hit = await getJson<InternatStudyGroup[]>(INTERNAT_S3.studyGroups);
  return Array.isArray(hit?.data) ? hit.data : [];
}

export async function saveInternatStudyGroups(groups: InternatStudyGroup[]) {
  await putJson(INTERNAT_S3.studyGroups, groups);
}

export async function getInternatSupervisorShifts(): Promise<InternatSupervisorShift[]> {
  const hit = await getJson<InternatSupervisorShift[]>(INTERNAT_S3.supervisorShifts);
  return Array.isArray(hit?.data) ? hit.data : [];
}

export async function saveInternatSupervisorShifts(shifts: InternatSupervisorShift[]) {
  await putJson(INTERNAT_S3.supervisorShifts, shifts);
}

async function loadInternatIncidentsFromDb(): Promise<InternatIncident[]> {
  const hit = await getJson<InternatIncident[]>(INTERNAT_S3.incidents);
  return Array.isArray(hit?.data) ? hit.data : [];
}

/**
 * Incidents internat — mis en cache Valkey (partagé entre instances, ~0,85 s
 * de lecture en base : liste stockée attribut par attribut). Cache vidé à
 * chaque écriture. `fresh` : lecture directe en base, pour les écritures
 * (lecture-modification-écriture) afin de ne jamais repartir d'une copie périmée.
 */
export async function getInternatIncidents(opts?: { fresh?: boolean }): Promise<InternatIncident[]> {
  const etabId = await resolveCurrentEtablissementId().catch(() => null);
  if (!etabId || opts?.fresh) return loadInternatIncidentsFromDb();
  return valkeyCached({
    key: valkeyKeyInternatIncidents(etabId),
    ttlSeconds: VALKEY_TTL.internatIncidents,
    loader: loadInternatIncidentsFromDb,
  });
}

export async function saveInternatIncidents(incidents: InternatIncident[]) {
  await putJson(INTERNAT_S3.incidents, incidents);
  const etabId = await resolveCurrentEtablissementId().catch(() => null);
  if (etabId) await valkeyDel(valkeyKeyInternatIncidents(etabId));
}

export async function getInternatMessages(): Promise<InternatMessage[]> {
  const hit = await getJson<InternatMessage[]>(INTERNAT_S3.messages);
  return Array.isArray(hit?.data) ? hit.data : [];
}

export async function saveInternatMessages(messages: InternatMessage[]) {
  await putJson(INTERNAT_S3.messages, messages);
}

export async function getInternatJournal(): Promise<InternatJournalEntry[]> {
  const hit = await getJson<InternatJournalEntry[]>(INTERNAT_S3.journal);
  return Array.isArray(hit?.data) ? hit.data : [];
}

export async function saveInternatJournal(entries: InternatJournalEntry[]) {
  await putJson(INTERNAT_S3.journal, entries);
}
