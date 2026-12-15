"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { useIsOrgAdmin } from "@/app/hooks/useIsOrgAdmin";
import { dash } from "@/app/lib/dashboard-brand";
import { DASH_CHIP_SHELL, DASH_NEWS_WIDTH } from "@/app/lib/dashboard-chip";
import type { DashboardTodayNewsItem } from "@/app/lib/dashboard-signals";
import WeekSheetQuickView from "@/app/components/Dashboard/WeekSheetQuickView";

type Props = {
  items: DashboardTodayNewsItem[];
  hasCurrentWeek: boolean;
  loading?: boolean;
  onWeekSheetUpdated?: () => void;
  /** Largeur fixe élargie (~+50 % vs 2× météo ; défaut true hors mobile full-bleed). */
  wide?: boolean;
  /** Variante dense pour la sidebar intranet. */
  variant?: "chip" | "sidebar";
};

const BIRTHDAY_SLIDE_ID = "anniversaires-du-jour";

/** Prénoms (ou noms) des personnes fêtées aujourd'hui ; liste vide si aucun ou si non autorisé. */
function useTodayBirthdayNames(): string[] {
  const [names, setNames] = useState<string[]>([]);
  useEffect(() => {
    const ctrl = new AbortController();
    fetch("/api/anniversaires", { cache: "no-store", credentials: "include", signal: ctrl.signal })
      .then(async (res) => {
        if (!res.ok) return;
        const json = (await res.json()) as {
          eleves?: { prenom: string; nom: string }[];
          personnels?: { prenom: string; nom: string }[];
        };
        const people = [...(json.personnels ?? []), ...(json.eleves ?? [])];
        setNames(people.map((p) => (p.prenom || p.nom || "").trim()).filter(Boolean));
      })
      .catch(() => {
        /* silencieux : réservé aux comptes internes */
      });
    return () => ctrl.abort();
  }, []);
  return names;
}

function birthdaySlide(names: string[]): DashboardTodayNewsItem | null {
  if (names.length === 0) return null;
  const shown = names.slice(0, 3).join(", ");
  const more = names.length > 3 ? ` et ${names.length - 3} autre${names.length - 3 > 1 ? "s" : ""}` : "";
  return {
    id: BIRTHDAY_SLIDE_ID,
    title:
      names.length === 1
        ? `🎂 Anniversaire de ${names[0]} aujourd’hui`
        : `🎂 ${names.length} anniversaires aujourd’hui`,
    time: names.length === 1 ? "Cliquez pour voir ceux de la semaine" : `${shown}${more}`,
  };
}

function isPdfFile(file: File): boolean {
  const type = (file.type || "").toLowerCase();
  const name = (file.name || "").toLowerCase();
  return type === "application/pdf" || type === "application/x-pdf" || name.endsWith(".pdf");
}

/** Même hauteur / forme que `DashboardWeather` ; largeur élargie (~+50 %). */
export default function DashboardTodayNews({
  items,
  hasCurrentWeek,
  loading,
  onWeekSheetUpdated,
  wide = true,
  variant = "chip",
}: Props) {
  const isOrgAdmin = useIsOrgAdmin();
  const birthdayNames = useTodayBirthdayNames();
  const hasBirthdays = birthdayNames.length > 0;
  /** Actualités du jour + une diapositive « anniversaires » en tête quand il y en a. */
  const slides = useMemo(() => {
    const slide = birthdaySlide(birthdayNames);
    const news = hasCurrentWeek ? items : [];
    return slide ? [slide, ...news] : news;
  }, [birthdayNames, hasCurrentWeek, items]);
  const fileRef = useRef<HTMLInputElement>(null);
  const [index, setIndex] = useState(0);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);
  /** Survol : le carrousel s’arrête ; clic : aperçu de la semaine. */
  const [hovered, setHovered] = useState(false);
  const [quickViewOpen, setQuickViewOpen] = useState(false);
  const paused = hovered || quickViewOpen;

  useEffect(() => {
    setIndex(0);
  }, [slides.map((i) => i.id).join("|")]);

  useEffect(() => {
    if (slides.length <= 1 || paused) return;
    const t = window.setInterval(() => {
      setIndex((i) => (i + 1) % slides.length);
    }, 5200);
    return () => window.clearInterval(t);
  }, [slides.length, paused]);

  useEffect(() => {
    if (!success) return;
    const t = window.setTimeout(() => setSuccess(null), 10_000);
    return () => window.clearTimeout(t);
  }, [success]);

  const handleFile = useCallback(
    async (file: File) => {
      if (!file || !isPdfFile(file)) {
        setError("Choisissez un fichier PDF.");
        setSuccess(null);
        return;
      }
      setImporting(true);
      setError(null);
      setSuccess(null);
      try {
        const fd = new FormData();
        fd.append("file", file, file.name || "feuille-semaine.pdf");
        const imp = await fetch("/api/dashboard/week-sheet/import", {
          method: "POST",
          body: fd,
        });
        const impJson = (await imp.json().catch(() => ({}))) as {
          error?: string;
          eventCount?: number;
          todayEventCount?: number;
          hasCurrentWeek?: boolean;
          weekLabel?: string | null;
        };
        if (!imp.ok) {
          throw new Error(impJson.error || "Analyse impossible.");
        }
        const weekCount = Number(impJson.eventCount ?? 0);
        const todayCount = Number(impJson.todayEventCount ?? 0);
        const label = impJson.weekLabel?.trim();
        if (todayCount > 0) {
          setSuccess(
            `${todayCount} actu${todayCount > 1 ? "s" : ""} aujourd’hui${label ? ` · ${label}` : ""}`,
          );
        } else if (weekCount > 0 && impJson.hasCurrentWeek) {
          setSuccess(
            `Semaine OK (${weekCount} créneaux) — rien pour aujourd’hui${label ? ` · ${label}` : ""}`,
          );
        } else if (weekCount > 0) {
          setSuccess(
            `${weekCount} créneau${weekCount > 1 ? "x" : ""} trouvés, mais pas la semaine en cours${label ? ` · ${label}` : ""}`,
          );
        } else {
          setSuccess("PDF importé — aucun créneau reconnu.");
        }
        onWeekSheetUpdated?.();
      } catch (e) {
        setError(e instanceof Error ? e.message : "Erreur inconnue.");
      } finally {
        setImporting(false);
        if (fileRef.current) fileRef.current.value = "";
      }
    },
    [onWeekSheetUpdated],
  );

  const current = slides[index] ?? slides[0];
  const empty = !loading && slides.length === 0;
  const meta = [current?.time, current?.location].filter(Boolean).join(" · ");
  const statusLine = importing
    ? "Analyse du PDF…"
    : error
      ? error
      : success
        ? success
        : null;

  /** Sidebar : toujours réserver 2 lignes (leading-snug = 1.375 → 2.75em) pour éviter le layout shift. */
  const sidebarTitleClass =
    variant === "sidebar"
      ? "line-clamp-2 min-h-[2.75em] text-[15px]"
      : "truncate text-lg";

  const body = loading || importing ? (
    <>
      <p className={`font-black leading-snug ${sidebarTitleClass} ${dash.ink}`}>
        {importing ? "Import…" : "…"}
      </p>
      {variant !== "sidebar" ? (
        <p className="truncate text-[10px] font-medium leading-tight text-stone-400">
          {importing ? "OCR + analyse" : "chargement"}
        </p>
      ) : (
        <p className="truncate text-[10px] font-medium leading-tight text-stone-400">
          {"\u00a0"}
        </p>
      )}
    </>
  ) : empty ? (
    <>
      <p className={`font-black leading-snug ${sidebarTitleClass} ${dash.ink}`}>
        Pas d&apos;actualité
      </p>
      <p
        className={`truncate text-[10px] font-medium leading-tight ${
          error ? "text-rose-600" : success ? "text-emerald-700" : "text-stone-400"
        }`}
        title={statusLine || "aujourd'hui"}
      >
        {statusLine || (variant === "sidebar" ? "\u00a0" : "aujourd'hui")}
      </p>
    </>
  ) : (
    <AnimatePresence mode="wait">
      <motion.div
        key={current?.id ?? index}
        initial={{ opacity: 0, y: 3 }}
        animate={{ opacity: 1, y: 0 }}
        exit={{ opacity: 0, y: -3 }}
        transition={{ duration: 0.28 }}
      >
        <p className={`font-black leading-snug ${sidebarTitleClass} ${dash.ink}`}>
          {current?.title}
        </p>
        <p
          className={`truncate text-[10px] font-medium leading-tight ${
            error ? "text-rose-600" : success ? "text-emerald-700" : "text-stone-400"
          }`}
          title={statusLine || meta || undefined}
        >
          {statusLine || meta || "\u00a0"}
        </p>
      </motion.div>
    </AnimatePresence>
  );

  const fileInput = isOrgAdmin ? (
    <input
      ref={fileRef}
      type="file"
      accept="application/pdf,.pdf"
      className="hidden"
      disabled={importing}
      onChange={(e) => {
        const f = e.target.files?.[0];
        if (f) void handleFile(f);
      }}
    />
  ) : null;

  const chipControls =
    slides.length > 1 || isOrgAdmin ? (
      <div className="flex shrink-0 flex-col items-end justify-center gap-1 self-stretch">
        {slides.length > 1 ? (
          <div className="flex items-center gap-1">
            {slides.map((item, i) => (
              <button
                key={item.id}
                type="button"
                aria-label={`Actualité ${i + 1}`}
                onClick={() => setIndex(i)}
                className={`h-1 rounded-full transition-all ${
                  i === index ? "w-3 bg-[var(--dash-primary)]" : "w-1.5 bg-stone-300"
                }`}
              />
            ))}
          </div>
        ) : null}
        {isOrgAdmin ? (
          <button
            type="button"
            disabled={importing}
            onClick={() => fileRef.current?.click()}
            className="text-[10px] font-bold leading-none text-[var(--dash-primary)] hover:underline disabled:opacity-50"
            title="Importer la feuille de semaine (PDF)"
          >
            {importing ? "…" : "PDF"}
          </button>
        ) : null}
      </div>
    ) : null;

  if (variant === "sidebar") {
    return (
      <div
        className="flex w-full items-start gap-2 overflow-hidden px-0.5 py-0"
        aria-label="Actualité du jour"
      >
        {fileInput}
        <span className="relative mt-0.5 shrink-0">
          {isOrgAdmin ? (
            <button
              type="button"
              disabled={importing}
              onClick={() => fileRef.current?.click()}
              className="text-xl leading-none transition hover:scale-105 disabled:opacity-50"
              title="Importer la feuille de semaine (PDF)"
              aria-label="Importer un PDF d'actualités"
            >
              📰
            </button>
          ) : (
            <span className="text-xl leading-none" aria-hidden>
              📰
            </span>
          )}
          {hasBirthdays ? (
            <button
              type="button"
              onClick={() => setQuickViewOpen(true)}
              className="absolute -bottom-2 -right-2.5 flex h-4 min-w-4 items-center justify-center gap-px rounded-full bg-rose-500 px-[3px] text-[8.5px] font-black leading-none text-white shadow ring-2 ring-white transition hover:scale-110"
              title={`${birthdayNames.length} anniversaire${birthdayNames.length > 1 ? "s" : ""} aujourd’hui — voir la semaine`}
              aria-label={`${birthdayNames.length} anniversaire${birthdayNames.length > 1 ? "s" : ""} aujourd’hui, voir la semaine`}
            >
              🎂{birthdayNames.length > 1 ? birthdayNames.length : ""}
            </button>
          ) : null}
        </span>
        <button
          type="button"
          onClick={() => setQuickViewOpen(true)}
          onMouseEnter={() => setHovered(true)}
          onMouseLeave={() => setHovered(false)}
          onFocus={() => setHovered(true)}
          onBlur={() => setHovered(false)}
          className="min-w-0 flex-1 cursor-pointer overflow-hidden rounded-lg text-left text-[15px] transition hover:bg-white/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--dash-primary)]"
          title={
            error ||
            success ||
            (hasBirthdays ? "Voir la feuille de semaine et les anniversaires" : "Voir la feuille de semaine")
          }
          aria-label={hasBirthdays ? "Voir la feuille de semaine et les anniversaires" : "Voir la feuille de semaine"}
          aria-haspopup="dialog"
        >
          {/* Titre 2 lignes (2.75em) + méta (~0.83em à 10px) : hauteur figée même à 1 ligne */}
          <div className="min-h-[calc(2.75em+0.833em)]">{body}</div>
        </button>
        <WeekSheetQuickView open={quickViewOpen} onClose={() => setQuickViewOpen(false)} />
      </div>
    );
  }

  return (
    <div
      className={`${DASH_CHIP_SHELL} ${wide ? DASH_NEWS_WIDTH : "w-full"}`}
      aria-label="Actualité du jour"
      title={error || success || current?.title || "Actualité du jour"}
    >
      {fileInput}
      <span className="text-2xl leading-none" aria-hidden>
        📰
      </span>
      <div className="min-w-0 flex-1 overflow-hidden">
        <p className={`text-[10px] font-bold uppercase tracking-widest ${dash.label}`}>
          Aujourd&apos;hui
        </p>
        {body}
      </div>
      {chipControls}
    </div>
  );
}
