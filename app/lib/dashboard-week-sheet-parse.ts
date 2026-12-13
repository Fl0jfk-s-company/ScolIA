import { getMistralApiKey } from "@/app/lib/tenant-config";
import { pickActiveWeekSheet } from "@/app/lib/dashboard-week-sheet-active";
import {
  keepSourcedStartTime,
  normalizeWeekDay,
  parseTimeToMinutes,
} from "@/app/lib/dashboard-week-sheet-time";
import type { WeekSheetData, WeekSheetEvent, WeekSheetWeek } from "@/app/lib/dashboard-week-sheet-types";
import {
  enrichWeekSheetWeek,
  inferWeekStartFromLabel,
  mergeWeeks,
  splitOcrByWeekSections,
  stripWeekendBlocks,
  type WeekSheetSection,
} from "@/app/lib/dashboard-week-sheet-week";

const MISTRAL_URL = "https://api.mistral.ai/v1/chat/completions";

type MistralEvent = {
  day?: string;
  startTime?: string;
  endTime?: string;
  title?: string;
  location?: string;
  notes?: string;
};

type MistralWeek = {
  weekLabel?: string;
  weekStart?: string;
  events?: MistralEvent[];
};

type MistralPayload = {
  weekLabel?: string;
  weekStart?: string;
  events?: MistralEvent[];
  weeks?: MistralWeek[];
};

function normalizeEvent(raw: MistralEvent, index: number, sourceText: string): WeekSheetEvent | null {
  const day = raw.day ? normalizeWeekDay(raw.day) : null;
  const title = raw.title?.trim();
  if (!day || !title) return null;
  const startTime = keepSourcedStartTime(raw.startTime, sourceText);
  const endRaw = raw.endTime?.trim();
  const endTime =
    startTime && endRaw && parseTimeToMinutes(endRaw) !== null ? endRaw : undefined;
  return {
    id: `ev-${index}`,
    day,
    startTime,
    endTime,
    title,
    location: raw.location?.trim() || undefined,
  };
}

/** Supprime les sous-descriptions (notes) et déduplique les créneaux. */
function sanitizeWeekEvents(events: WeekSheetEvent[]): WeekSheetEvent[] {
  const deduped = new Map<string, WeekSheetEvent>();
  for (const ev of events) {
    const clean: WeekSheetEvent = {
      id: ev.id,
      day: ev.day,
      startTime: ev.startTime,
      endTime: ev.endTime,
      title: ev.title,
      ...(ev.location?.trim() ? { location: ev.location.trim() } : {}),
    };
    const key = `${clean.day}|${clean.startTime}|${clean.endTime ?? ""}|${clean.title.toLowerCase()}`;
    if (!deduped.has(key)) deduped.set(key, clean);
  }
  return [...deduped.values()];
}

function normalizeWeek(raw: MistralWeek, weekIndex: number, sourceText: string): WeekSheetWeek | null {
  const events = sanitizeWeekEvents(
    (raw.events ?? [])
      .map((ev, i) => normalizeEvent(ev, weekIndex * 1000 + i, sourceText))
      .filter((ev): ev is WeekSheetEvent => ev !== null),
  );
  if (events.length === 0) return null;
  const weekLabel = raw.weekLabel?.trim() || undefined;
  const weekStart = raw.weekStart?.trim() || inferWeekStartFromLabel(weekLabel);
  return enrichWeekSheetWeek({ weekLabel, weekStart, events });
}

function buildPrompt(ocrText: string, singleWeek: boolean): string {
  const scope = singleWeek
    ? "Extrais les créneaux de CETTE semaine uniquement (le texte ne couvre qu'une semaine)."
    : "Le document peut contenir PLUSIEURS semaines : extrais CHAQUE semaine séparément.";
  const year = new Date().getFullYear();
  const exampleMonday = `${year}-09-07`;

  return (
    `Tu analyses une feuille de semaine (planning) d'un établissement scolaire en France.\n` +
    `${scope}\n` +
    `Pour chaque semaine, extrais TOUS les créneaux / rendez-vous / réunions / activités du lundi au vendredi.\n` +
    `IMPORTANT : chaque activité distincte = une entrée séparée dans events (absence d'un prof, réunion, consigne horaire, etc.).\n` +
    `Si aucun horaire n'est écrit pour une activité, OMETS startTime et endTime — n'invente jamais d'heure (surtout pas 8h00).\n` +
    `Les mentions « Matin » ou « Après-midi » restent dans title.\n` +
    `Ignore tout ce qui concerne le samedi et le dimanche : ne le rattache jamais au vendredi.\n` +
    `Le texte peut couvrir plusieurs pages (en-tête répété) : traite tous les jours jusqu'à la fin.\n` +
    `Si seule l'heure de début est indiquée (pas de fin), mets startTime et OMETS endTime — ne l'invente jamais.\n` +
    `Ne mets JAMAIS d'information dans "notes" : laisse notes vide ou omets le champ.\n` +
    `Année civile courante : ${year}. Si le PDF n'indique pas l'année, utilise ${year}.\n` +
    `Réponds UNIQUEMENT en JSON valide avec ce schéma :\n` +
    `{\n` +
    `  "weeks": [\n` +
    `    {\n` +
    `      "weekLabel": "Semaine du 7 au 13 septembre ${year}",\n` +
    `      "weekStart": "${exampleMonday}",\n` +
    `      "events": [\n` +
    `        {\n` +
    `          "day": "lundi|mardi|mercredi|jeudi|vendredi",\n` +
    `          "startTime": "8h30 ou 08:30, champ omis si aucun horaire",\n` +
    `          "endTime": "9h15",\n` +
    `          "title": "intitulé complet (ex. Absence de M. Dupont)",\n` +
    `          "location": "lieu physique uniquement, sinon vide"\n` +
    `        }\n` +
    `      ]\n` +
    `    }\n` +
    `  ]\n` +
    `}\n` +
    `Règles : weekStart = date du LUNDI (YYYY-MM-DD) en ${year} sauf si une autre année est écrite dans le PDF, pas de sous-texte ni notes, jours en français, heures 8h30 ou 08:30, pas de texte hors JSON.\n\n` +
    `Texte OCR :\n${ocrText}`
  );
}

async function callMistral(apiKey: string, ocrText: string, singleWeek: boolean): Promise<MistralPayload> {
  const res = await fetch(MISTRAL_URL, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${apiKey}`,
    },
    body: JSON.stringify({
      model: "mistral-small-2603",
      temperature: 0.1,
      response_format: { type: "json_object" },
      messages: [{ role: "user", content: buildPrompt(ocrText, singleWeek) }],
    }),
  });

  if (!res.ok) {
    const err = await res.text().catch(() => "");
    throw new Error(`Analyse IA échouée (${res.status})${err ? ` : ${err.slice(0, 200)}` : ""}`);
  }

  const data = await res.json();
  try {
    return JSON.parse(data?.choices?.[0]?.message?.content ?? "{}") as MistralPayload;
  } catch {
    throw new Error("Réponse IA illisible.");
  }
}

function payloadToWeeks(parsed: MistralPayload, indexOffset: number, sourceText: string): WeekSheetWeek[] {
  const fromWeeks = (parsed.weeks ?? [])
    .map((w, i) => normalizeWeek(w, indexOffset + i, sourceText))
    .filter((w): w is WeekSheetWeek => w !== null);

  if (fromWeeks.length > 0) return fromWeeks;

  const legacy = normalizeWeek(parsed, indexOffset, sourceText);
  return legacy ? [legacy] : [];
}

/** Les dates lues dans l'en-tête du PDF priment sur celles déduites par l'IA. */
function applySectionHeader(weeks: WeekSheetWeek[], section: WeekSheetSection): WeekSheetWeek[] {
  const { header, weekStart } = section;
  if (!header) return weeks;
  return weeks.map((week) =>
    enrichWeekSheetWeek({
      ...week,
      weekLabel: weekStart ? week.weekLabel || header : header,
      weekStart: weekStart ?? week.weekStart,
    }),
  );
}

export async function parseWeekSheetWithMistral(ocrText: string): Promise<WeekSheetData> {
  const apiKey = await getMistralApiKey();
  if (!apiKey) {
    throw new Error("Clé Mistral non configurée — impossible d'analyser la feuille.");
  }

  const sections = splitOcrByWeekSections(stripWeekendBlocks(ocrText));
  const weeks: WeekSheetWeek[] = [];

  for (let i = 0; i < sections.length; i++) {
    const section = sections[i];
    const parsed = await callMistral(apiKey, section.text, Boolean(section.header));
    weeks.push(...applySectionHeader(payloadToWeeks(parsed, i, section.text), section));
  }

  const uniqueWeeks = mergeWeeks(weeks);

  if (uniqueWeeks.length === 0) {
    throw new Error("Aucun créneau reconnu dans la feuille — vérifiez le PDF.");
  }

  const base: WeekSheetData = {
    weeks: uniqueWeeks,
    weekLabel: uniqueWeeks[0].weekLabel,
    weekStart: uniqueWeeks[0].weekStart,
    events: uniqueWeeks[0].events,
    rawTextPreview: ocrText.slice(0, 500),
  };

  return pickActiveWeekSheet(base);
}
