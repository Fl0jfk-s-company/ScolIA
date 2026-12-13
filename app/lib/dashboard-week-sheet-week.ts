import { calendarDateKeyParis } from "@/app/lib/domain-planning-dates";
import type { WeekSheetEvent, WeekSheetWeek } from "@/app/lib/dashboard-week-sheet-types";

const FRENCH_MONTHS: Record<string, number> = {
  janvier: 1,
  fevrier: 2,
  mars: 3,
  avril: 4,
  mai: 5,
  juin: 6,
  juillet: 7,
  aout: 8,
  septembre: 9,
  octobre: 10,
  novembre: 11,
  decembre: 12,
};

function normalizeLabel(label: string): string {
  return label
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase();
}

function daysBetweenKeys(a: string, b: string): number {
  const [ay, am, ad] = a.split("-").map(Number);
  const [by, bm, bd] = b.split("-").map(Number);
  const ms =
    Date.UTC(by, bm - 1, bd, 12, 0, 0) - Date.UTC(ay, am - 1, ad, 12, 0, 0);
  return Math.round(ms / 86_400_000);
}

/**
 * Si l'année Mistral/OCR est décalée (ex. 2025 alors qu'on est en 2026),
 * on recentre sur l'année civile la plus proche de la date de référence.
 */
export function coerceWeekStartNearRef(
  weekStart: string | undefined,
  refDate: Date = new Date(),
): string | undefined {
  const raw = weekStart?.trim();
  if (!raw || !/^\d{4}-\d{2}-\d{2}$/.test(raw)) return raw || undefined;

  const today = calendarDateKeyParis(refDate);
  const year = Number(raw.slice(0, 4));
  const md = raw.slice(4); // -MM-DD
  const candidates = [
    raw,
    `${year - 1}${md}`,
    `${year + 1}${md}`,
    `${refDate.getFullYear()}${md}`,
  ];
  let best = raw;
  let bestDist = Math.abs(daysBetweenKeys(today, raw));
  for (const c of candidates) {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(c)) continue;
    const dist = Math.abs(daysBetweenKeys(today, c));
    if (dist < bestDist) {
      best = c;
      bestDist = dist;
    }
  }
  return best;
}

/** Déduit le lundi (YYYY-MM-DD) depuis un libellé « Semaine du 8 au 14 juin ». */
export function inferWeekStartFromLabel(label?: string, refYear?: number): string | undefined {
  if (!label?.trim()) return undefined;
  const text = normalizeLabel(label);
  const match = text.match(/du\s+(\d{1,2})\s+au\s+(\d{1,2})\s+([a-z]+)(?:\s+(\d{4}))?/);
  if (!match) return undefined;

  const day = Number(match[1]);
  const month = FRENCH_MONTHS[match[3]];
  if (!month || day < 1 || day > 31) return undefined;

  const year = match[4] ? Number(match[4]) : (refYear ?? new Date().getFullYear());
  const raw = `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
  return coerceWeekStartNearRef(raw);
}

export function enrichWeekSheetWeek(week: WeekSheetWeek): WeekSheetWeek {
  const weekStart = coerceWeekStartNearRef(
    week.weekStart?.trim() || inferWeekStartFromLabel(week.weekLabel),
  );
  return {
    ...week,
    weekStart,
  };
}

export type WeekSheetSection = {
  /** En-tête « Semaine du … » nettoyé (absent si aucun en-tête reconnu). */
  header?: string;
  /** Lundi (YYYY-MM-DD) lu dans l'en-tête. */
  weekStart?: string;
  text: string;
};

/** En-tête de page : en début de ligne et avec des dates (pas « Semaine du goût »). */
const WEEK_HEADER_RE = /^[ \t#*_|>]*semaine\s+du\s+(?:1\s*er|\d{1,2})(?!\d)[^\n]*?\bau\b[^\n]*/gim;

/** « SEMAINE DU 30 NOVEMBRE AU 06 DÉCEMBRE 2026 » → 2026-11-30. */
export function parseWeekHeaderStart(header: string, refYear?: number): string | undefined {
  const text = normalizeLabel(header).replace(/[*_$^{}]/g, " ");
  const match = text.match(
    /du\s+(\d{1,2})(?:\s*er)?(?:\s+([a-z]+))?(?:\s+(\d{4}))?\s+au\s+\d{1,2}(?:\s*er)?\s+([a-z]+)(?:\s+(\d{4}))?/,
  );
  if (!match) return undefined;

  const day = Number(match[1]);
  const endMonth = FRENCH_MONTHS[match[4]];
  const month = match[2] ? FRENCH_MONTHS[match[2]] : endMonth;
  if (!month || !endMonth || day < 1 || day > 31) return undefined;

  const endYear = match[5] ? Number(match[5]) : undefined;
  const year = match[3]
    ? Number(match[3])
    : endYear !== undefined
      ? endYear - (month > endMonth ? 1 : 0)
      : (refYear ?? new Date().getFullYear());
  return [year, String(month).padStart(2, "0"), String(day).padStart(2, "0")].join("-");
}

function cleanWeekHeader(line: string): string {
  return line
    .replace(/[#*_|>]+/g, " ")
    .replace(/\s+semaine\s+[ab]\b.*$/i, "")
    .replace(/\s+/g, " ")
    .trim();
}

/** Retire le bloc samedi / dimanche en bas de page : seuls lundi à vendredi comptent. */
export function stripWeekendBlocks(ocrText: string): string {
  const weekendHeading = /^[ \t#*_|:\-\d]*(?:SAMEDI|DIMANCHE)(?:[ \t#*_|:\-\d]|SAMEDI|DIMANCHE)*$/;
  const weekHeader = new RegExp(WEEK_HEADER_RE.source, "i");
  let skipping = false;
  return ocrText
    .split("\n")
    .filter((line) => {
      // Le bloc s'arrête à la page ou à la semaine suivante.
      if (/^--- Page \d+ ---/.test(line) || weekHeader.test(line)) {
        skipping = false;
      } else if (weekendHeading.test(line.trimEnd())) {
        skipping = true;
      }
      return !skipping;
    })
    .join("\n");
}

/**
 * Une section par semaine. L'en-tête est répété sur chaque page : les morceaux
 * d'une même semaine sont recollés dans l'ordre. Une page sans en-tête reste
 * rattachée à la semaine précédente.
 */
export function splitOcrByWeekSections(ocrText: string): WeekSheetSection[] {
  const markers = [...ocrText.matchAll(WEEK_HEADER_RE)];
  if (markers.length === 0) return [{ text: ocrText }];

  const sections = new Map<string, WeekSheetSection>();
  for (let i = 0; i < markers.length; i++) {
    const start = i === 0 ? 0 : (markers[i].index ?? 0);
    const end = markers[i + 1]?.index ?? ocrText.length;
    const chunk = ocrText.slice(start, end).trim();
    const header = cleanWeekHeader(markers[i][0]);
    const weekStart = parseWeekHeaderStart(header);
    const key = weekStart ?? normalizeLabel(header);
    const known = sections.get(key);
    if (known) known.text += "\n\n" + chunk;
    else sections.set(key, { header, weekStart, text: chunk });
  }
  return [...sections.values()];
}

function eventKey(ev: WeekSheetEvent): string {
  return [ev.day, ev.startTime, ev.endTime ?? "", ev.title.toLowerCase()].join("|");
}

/** Réunit les entrées d'une même semaine sans perdre de créneau. */
export function mergeWeeks(weeks: WeekSheetWeek[]): WeekSheetWeek[] {
  const merged: WeekSheetWeek[] = [];
  for (const week of weeks) {
    const known = merged.find((other) =>
      other.weekStart && week.weekStart
        ? other.weekStart === week.weekStart
        : Boolean(other.weekLabel) && other.weekLabel === week.weekLabel,
    );
    if (known) known.events.push(...week.events);
    else merged.push({ ...week, events: [...week.events] });
  }
  return merged.map((week, weekIndex) => {
    const unique = new Map<string, WeekSheetEvent>();
    for (const ev of week.events) if (!unique.has(eventKey(ev))) unique.set(eventKey(ev), ev);
    return {
      ...week,
      events: [...unique.values()].map((ev, i) => ({ ...ev, id: "ev-" + (weekIndex * 1000 + i) })),
    };
  });
}
