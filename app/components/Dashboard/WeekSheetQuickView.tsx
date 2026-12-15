"use client";

import { useEffect, useMemo, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { calendarDateKeyParis } from "@/app/lib/domain-planning-dates";
import { compareStartTimes, parseTimeToMinutes } from "@/app/lib/dashboard-week-sheet-time";
import {
  WEEK_DAYS,
  type WeekDayKey,
  type WeekSheetData,
  type WeekSheetEvent,
} from "@/app/lib/dashboard-week-sheet-types";

type Props = {
  open: boolean;
  onClose: () => void;
};

type DayBirthdays = {
  eleves: { prenom: string; nom: string; classe: string }[];
  personnels: { prenom: string; nom: string; fonction: string }[];
};

type BirthdayPerson = {
  key: string;
  name: string;
  detail: string;
  kind: "eleve" | "personnel";
  /** « sam. » / « dim. » quand l'anniversaire tombe le week-end (affiché le vendredi). */
  weekend?: string;
};

/** Au-delà, « + N autres » (rare : on préfère tout afficher sans clic). */
const MAX_BIRTHDAYS_COLLAPSED = 8;

function addDays(key: string, days: number): string {
  const [y, m, d] = key.split("-").map(Number);
  const next = new Date(Date.UTC(y, m - 1, d + days, 12, 0, 0));
  return next.toISOString().slice(0, 10);
}

/** Lundi (YYYY-MM-DD) de la semaine contenant `key`. */
function mondayOf(key: string): string {
  const [y, m, d] = key.split("-").map(Number);
  const wd = new Date(Date.UTC(y, m - 1, d, 12)).getUTCDay(); // 0 = dimanche
  return addDays(key, wd === 0 ? -6 : 1 - wd);
}

function todayWeekDay(): WeekDayKey | null {
  const wd = new Intl.DateTimeFormat("en-US", { timeZone: "Europe/Paris", weekday: "short" }).format(
    new Date(),
  );
  const map: Record<string, WeekDayKey> = { Mon: "mon", Tue: "tue", Wed: "wed", Thu: "thu", Fri: "fri" };
  return map[wd] ?? null;
}

function nowMinutesParis(): number {
  const parts = new Intl.DateTimeFormat("en-GB", {
    timeZone: "Europe/Paris",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).formatToParts(new Date());
  const h = Number(parts.find((p) => p.type === "hour")?.value ?? 0);
  const m = Number(parts.find((p) => p.type === "minute")?.value ?? 0);
  return h * 60 + m;
}

function shortDate(key: string): string {
  const [y, m, d] = key.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d, 12)).toLocaleDateString("fr-FR", {
    day: "numeric",
    month: "short",
    timeZone: "Europe/Paris",
  });
}

function dayNumber(key: string): string {
  return String(Number(key.split("-")[2]));
}

function sortEvents(events: WeekSheetEvent[]): WeekSheetEvent[] {
  return [...events].sort((a, b) => compareStartTimes(a.startTime, b.startTime));
}

/** Un événement du jour est « passé » quand sa fin (ou son début + 1 h) est dépassée. */
function isPast(ev: WeekSheetEvent, now: number): boolean {
  const start = parseTimeToMinutes(ev.startTime);
  if (start === null) return false;
  const end = parseTimeToMinutes(ev.endTime) ?? start + 60;
  return end <= now;
}

function toPeople(day: DayBirthdays | undefined, prefix: string, weekend?: string): BirthdayPerson[] {
  if (!day) return [];
  return [
    ...(day.eleves ?? []).map((e, i) => ({
      key: `${prefix}e${i}`,
      name: `${e.prenom} ${e.nom}`.trim(),
      detail: e.classe || "",
      kind: "eleve" as const,
      weekend,
    })),
    ...(day.personnels ?? []).map((p, i) => ({
      key: `${prefix}p${i}`,
      name: `${p.prenom} ${p.nom}`.trim(),
      detail: p.fonction || "",
      kind: "personnel" as const,
      weekend,
    })),
  ];
}

function useIsMobile(): boolean {
  const [mobile, setMobile] = useState(false);
  useEffect(() => {
    const media = window.matchMedia("(max-width: 639px)");
    const update = () => setMobile(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);
  return mobile;
}

function EventRow({ ev, past }: { ev: WeekSheetEvent; past: boolean }) {
  const start = ev.startTime?.trim() || "";
  const end = ev.endTime?.trim();
  const hasEnd = !!end && parseTimeToMinutes(end) !== null;
  const tooltip = [
    start ? `${start}${hasEnd ? ` – ${end}` : ""}` : null,
    ev.title,
    ev.location ? `📍 ${ev.location}` : null,
    ev.notes || null,
  ]
    .filter(Boolean)
    .join("\n");
  return (
    <li
      title={tooltip}
      className={`flex gap-2 rounded-lg px-1.5 py-1 transition hover:bg-stone-100 ${past ? "opacity-45" : ""}`}
    >
      <span className="w-9 shrink-0 pt-px text-right text-[10.5px] font-bold leading-tight tabular-nums text-[var(--dash-mid)]">
        {start || "·"}
        {hasEnd ? <span className="block font-medium text-stone-400">{end}</span> : null}
      </span>
      <span className="min-w-0 flex-1 border-l border-stone-200 pl-2">
        <span className="block break-words text-[12px] font-semibold leading-snug text-[var(--dash-ink)]">
          {ev.title}
        </span>
        {ev.location ? (
          <span className="block break-words text-[10.5px] leading-tight text-stone-500">📍 {ev.location}</span>
        ) : null}
      </span>
    </li>
  );
}

function DayBirthdaysBox({ people, highlight }: { people: BirthdayPerson[]; highlight: boolean }) {
  const [expanded, setExpanded] = useState(false);
  if (people.length === 0) return null;
  const shown = expanded ? people : people.slice(0, MAX_BIRTHDAYS_COLLAPSED);
  const hidden = people.length - shown.length;
  return (
    <div
      className={`mx-1.5 mt-1.5 shrink-0 rounded-xl px-2 py-1.5 ${
        highlight
          ? "bg-gradient-to-r from-amber-100 via-rose-100 to-violet-100 ring-1 ring-rose-200"
          : "bg-rose-50/70"
      }`}
    >
      <ul className={`space-y-px ${expanded ? "max-h-40 overflow-y-auto [scrollbar-width:thin]" : ""}`}>
        {shown.map((p) => (
          <li
            key={p.key}
            className="flex min-w-0 gap-1 text-[11px] leading-snug"
            title={[p.name, p.detail, p.weekend ? `(${p.weekend})` : ""].filter(Boolean).join(" · ")}
          >
            <span aria-hidden className="shrink-0">
              🎂
            </span>
            <span className="flex min-w-0 flex-wrap items-baseline gap-x-1">
              <span className="font-semibold text-[var(--dash-ink)]">{p.name}</span>
              {p.detail ? <span className="truncate text-[10px] text-stone-500">{p.detail}</span> : null}
              {p.weekend ? (
                <span className="rounded bg-white/80 px-1 text-[9px] font-bold uppercase text-rose-600">
                  {p.weekend}
                </span>
              ) : null}
            </span>
          </li>
        ))}
      </ul>
      {hidden > 0 || expanded ? (
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="mt-0.5 text-[10px] font-bold text-rose-700 hover:underline"
        >
          {expanded ? "Réduire" : `+ ${hidden} autre${hidden > 1 ? "s" : ""}`}
        </button>
      ) : null}
    </div>
  );
}

/** Feuille de semaine + anniversaires de chaque jour : la semaine sur tablette/bureau, un jour à la fois sur mobile. */
export default function WeekSheetQuickView({ open, onClose }: Props) {
  const isMobile = useIsMobile();
  const [mounted, setMounted] = useState(false);
  const [data, setData] = useState<WeekSheetData | null>(null);
  const [birthdays, setBirthdays] = useState<Record<string, DayBirthdays> | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [mobileDayKey, setMobileDayKey] = useState<WeekDayKey | null>(null);
  const [now, setNow] = useState(() => nowMinutesParis());

  useEffect(() => setMounted(true), []);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    setBirthdays(null);
    setNow(nowMinutesParis());
    setMobileDayKey(null);
    fetch("/api/dashboard/week-sheet", { cache: "no-store" })
      .then(async (res) => {
        const json = (await res.json().catch(() => ({}))) as { data?: WeekSheetData | null; error?: string };
        if (!res.ok) throw new Error(json.error || "Chargement impossible.");
        if (!cancelled) setData(json.data ?? null);
      })
      .catch((e) => {
        if (!cancelled) setError(e instanceof Error ? e.message : "Chargement impossible.");
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    const timer = window.setInterval(() => setNow(nowMinutesParis()), 60_000);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.clearInterval(timer);
    };
  }, [open, onClose]);

  const view = useMemo(() => {
    const todayKey = calendarDateKeyParis();
    const sheetStart = data?.weekStart && /^\d{4}-\d{2}-\d{2}$/.test(data.weekStart) ? data.weekStart : null;
    // Sans date sur la feuille, on cale les jours sur la semaine en cours.
    const weekStart = sheetStart ?? mondayOf(todayKey);
    const isCurrentWeek = todayKey >= weekStart && todayKey <= addDays(weekStart, 4);
    const today = isCurrentWeek ? todayWeekDay() : null;
    const days = WEEK_DAYS.map((d, i) => ({
      ...d,
      date: addDays(weekStart, i),
      isToday: today === d.key,
      events: sortEvents((data?.events ?? []).filter((ev) => ev.day === d.key)),
    }));
    return { days, isCurrentWeek, today, weekStart, hasSheetDate: !!sheetStart };
  }, [data]);

  // Anniversaires de la semaine affichée (réservés aux comptes internes ; tout refus est silencieux).
  useEffect(() => {
    if (!open || loading) return;
    let cancelled = false;
    fetch(`/api/anniversaires?semaine=${encodeURIComponent(view.weekStart)}`, {
      cache: "no-store",
      credentials: "include",
    })
      .then(async (res) => (res.ok ? ((await res.json()) as { jours?: Record<string, DayBirthdays> }) : null))
      .then((json) => {
        if (!cancelled) setBirthdays(json?.jours ?? null);
      })
      .catch(() => {
        if (!cancelled) setBirthdays(null);
      });
    return () => {
      cancelled = true;
    };
  }, [open, loading, view.weekStart]);

  const peopleByDay = useMemo(() => {
    const map: Partial<Record<WeekDayKey, BirthdayPerson[]>> = {};
    if (!birthdays) return map;
    for (const d of view.days) map[d.key] = toPeople(birthdays[d.date], d.key);
    // Les anniversaires du week-end sont rappelés le vendredi.
    map.fri = [
      ...(map.fri ?? []),
      ...toPeople(birthdays[addDays(view.weekStart, 5)], "sat", "sam."),
      ...toPeople(birthdays[addDays(view.weekStart, 6)], "sun", "dim."),
    ];
    return map;
  }, [birthdays, view.days, view.weekStart]);

  const todayBirthdays = view.today ? (peopleByDay[view.today]?.filter((p) => !p.weekend).length ?? 0) : 0;
  const totalEvents = data?.events?.length ?? 0;
  const selectedMobileKey = mobileDayKey ?? view.today ?? "mon";
  const visibleDays = isMobile ? view.days.filter((d) => d.key === selectedMobileKey) : view.days;
  const gridColumns = isMobile
    ? "minmax(0, 1fr)"
    : view.days.map((d) => (d.isToday ? "minmax(0, 1.35fr)" : "minmax(0, 1fr)")).join(" ");

  const subtitle =
    data?.weekLabel?.trim() || (view.hasSheetDate ? `Semaine du ${shortDate(view.weekStart)}` : null);
  const todayRaw = new Date().toLocaleDateString("fr-FR", {
    weekday: "long",
    day: "numeric",
    month: "long",
    timeZone: "Europe/Paris",
  });
  const todayLabel = todayRaw.charAt(0).toUpperCase() + todayRaw.slice(1);

  if (!mounted) return null;

  return createPortal(
    <AnimatePresence>
      {open ? (
        <motion.div
          key="week-sheet-quick-view"
          className="fixed inset-0 z-[80] flex items-center justify-center bg-stone-900/40 p-2 backdrop-blur-[2px] sm:p-4 print:hidden"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.15 }}
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) onClose();
          }}
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label="Feuille de semaine"
            className="flex h-[calc(100dvh-1rem)] w-full max-w-[min(96vw,110rem)] flex-col overflow-hidden rounded-3xl bg-[#f7f7f4] shadow-2xl ring-1 ring-black/5 sm:h-[calc(100dvh-2rem)]"
            initial={{ opacity: 0, y: 10, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 10, scale: 0.98 }}
            transition={{ duration: 0.18 }}
          >
            {/* En-tête */}
            <div className="flex shrink-0 items-center justify-between gap-3 px-4 pb-2.5 pt-3 sm:px-5">
              <div className="flex min-w-0 items-center gap-3">
                <span
                  aria-hidden
                  className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl bg-white text-xl shadow-sm ring-1 ring-black/5"
                >
                  📰
                </span>
                <div className="min-w-0">
                  <p className="truncate text-base font-black leading-tight text-[var(--dash-ink)] sm:text-lg">
                    {subtitle || "Feuille de semaine"}
                  </p>
                  <p className="truncate text-xs font-medium text-stone-500">
                    {todayLabel}
                    {totalEvents > 0 ? ` · ${totalEvents} rendez-vous dans la semaine` : ""}
                  </p>
                </div>
              </div>
              <div className="flex shrink-0 items-center gap-2">
                {todayBirthdays > 0 ? (
                  <span className="hidden items-center gap-1 rounded-full bg-gradient-to-r from-amber-100 to-rose-100 px-3 py-1 text-xs font-bold text-rose-700 ring-1 ring-rose-200 sm:inline-flex">
                    🎂 {todayBirthdays} anniversaire{todayBirthdays > 1 ? "s" : ""} aujourd’hui
                  </span>
                ) : null}
                <button
                  type="button"
                  onClick={onClose}
                  className="inline-flex h-9 w-9 items-center justify-center rounded-full bg-white text-[var(--dash-ink)] shadow-sm ring-1 ring-black/5 transition hover:bg-stone-100"
                  aria-label="Fermer"
                >
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} className="h-4 w-4" aria-hidden>
                    <path strokeLinecap="round" strokeLinejoin="round" d="M6 18 18 6M6 6l12 12" />
                  </svg>
                </button>
              </div>
            </div>

            <div className="flex min-h-0 flex-1 flex-col px-3 pb-3 sm:px-4 sm:pb-4">
              {data && !loading && !view.isCurrentWeek && totalEvents > 0 ? (
                <p className="mb-2 shrink-0 rounded-xl bg-amber-50 px-3 py-1.5 text-xs font-medium text-amber-800 ring-1 ring-amber-200">
                  Ce n’est pas la semaine en cours : dernière feuille importée.
                </p>
              ) : null}

              {isMobile && !loading && !error ? (
                <div className="mb-2 grid shrink-0 grid-cols-5 gap-1" role="tablist" aria-label="Jour affiché">
                  {view.days.map((d) => {
                    const active = d.key === selectedMobileKey;
                    const hasBirthday = (peopleByDay[d.key]?.length ?? 0) > 0;
                    return (
                      <button
                        key={d.key}
                        type="button"
                        role="tab"
                        aria-selected={active}
                        onClick={() => setMobileDayKey(d.key)}
                        className={`relative rounded-xl py-1.5 text-center transition ${
                          active
                            ? "bg-[var(--dash-ink)] text-white"
                            : "bg-white text-[var(--dash-ink)] ring-1 ring-black/5"
                        } ${d.isToday && !active ? "ring-2 ring-[var(--dash-ink)]" : ""}`}
                      >
                        <span className="block text-[10px] font-bold uppercase">{d.short}</span>
                        <span className="block text-sm font-black leading-tight">{dayNumber(d.date)}</span>
                        {hasBirthday ? (
                          <span aria-label="anniversaire" className="absolute -right-1 -top-1.5 text-[11px]">
                            🎂
                          </span>
                        ) : null}
                      </button>
                    );
                  })}
                </div>
              ) : null}

              {loading ? (
                <p className="py-10 text-center text-sm text-stone-500">Chargement…</p>
              ) : error ? (
                <p className="py-10 text-center text-sm text-rose-600">{error}</p>
              ) : (
                <>
                  {totalEvents === 0 ? (
                    <p className="mb-2 shrink-0 text-center text-xs text-stone-500">
                      Aucune feuille de semaine importée.
                    </p>
                  ) : null}
                  <div className="grid min-h-0 flex-1 gap-2" style={{ gridTemplateColumns: gridColumns, gridTemplateRows: "minmax(0, 1fr)" }}>
                    {visibleDays.map((d) => {
                      const people = peopleByDay[d.key] ?? [];
                      return (
                        <section
                          key={d.key}
                          className={`flex min-h-0 min-w-0 flex-col overflow-hidden rounded-2xl bg-white ${
                            d.isToday ? "shadow-md ring-2 ring-[var(--dash-ink)]" : "ring-1 ring-black/5"
                          }`}
                        >
                          <header
                            className={`flex shrink-0 items-center justify-between gap-1 px-3 py-2 ${
                              d.isToday ? "bg-[var(--dash-ink)] text-white" : "border-b border-stone-100"
                            }`}
                          >
                            <span className="flex min-w-0 items-baseline gap-1.5 whitespace-nowrap">
                              <span className="text-xs font-black uppercase tracking-wide">
                                {isMobile || d.isToday ? d.label : d.short}
                              </span>
                              <span className={`text-[11px] ${d.isToday ? "text-white/70" : "text-stone-400"}`}>
                                {shortDate(d.date)}
                              </span>
                            </span>
                            {d.isToday ? (
                              <span className="rounded-full bg-white/15 px-2 py-0.5 text-[9px] font-bold uppercase tracking-wider">
                                Aujourd’hui
                              </span>
                            ) : d.events.length > 0 ? (
                              <span className="text-[10px] font-semibold text-stone-400">{d.events.length}</span>
                            ) : null}
                          </header>
                          <DayBirthdaysBox people={people} highlight={d.isToday} />
                          {d.events.length === 0 ? (
                            <p className="flex flex-1 items-center justify-center p-3 text-[11px] text-stone-300">
                              Rien de prévu
                            </p>
                          ) : (
                            <ul className="min-h-0 flex-1 space-y-0.5 overflow-y-auto p-1.5 [scrollbar-width:thin]">
                              {d.events.map((ev) => (
                                <EventRow key={ev.id} ev={ev} past={d.isToday && isPast(ev, now)} />
                              ))}
                            </ul>
                          )}
                        </section>
                      );
                    })}
                  </div>
                </>
              )}
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>,
    document.body,
  );
}
