"use client";

import { useMemo, useState, useEffect, useRef } from "react";
import {
  isoToDateTimeLocal,
  type PartenariatCreneauRecord,
  type PartenariatPartnerSpace,
} from "@/app/lib/partenariats-types";

type Props = { token: string; initialSpace: PartenariatPartnerSpace };

type FormState = {
  mode: "create" | "edit";
  creneauId: string | null;
  date: string; // YYYY-MM-DD
  start: string; // HH:MM
  end: string; // HH:MM ou ""
  places: string;
  location: string;
  notes: string;
  /** Nombre d’élèves déjà placés (modification). */
  placed: number;
};

const TZ = "Europe/Paris";

const dateFmt = new Intl.DateTimeFormat("fr-FR", {
  weekday: "long",
  day: "numeric",
  month: "long",
  year: "numeric",
  timeZone: TZ,
});
const timeFmt = new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: TZ });
const shortFmt = new Intl.DateTimeFormat("fr-FR", {
  weekday: "short",
  day: "numeric",
  month: "short",
  hour: "2-digit",
  minute: "2-digit",
  timeZone: TZ,
});

function capitalize(s: string): string {
  return s ? s.charAt(0).toUpperCase() + s.slice(1) : s;
}

function plural(s: string): string {
  if (/[sxz]$/i.test(s)) return s;
  if (/(au|eu)$/i.test(s)) return `${s}x`;
  return `${s}s`;
}

function formatDay(iso: string): string {
  return capitalize(dateFmt.format(new Date(iso)));
}

function formatHours(c: PartenariatCreneauRecord): string {
  const start = timeFmt.format(new Date(c.startsAt));
  return c.endsAt ? `${start} – ${timeFmt.format(new Date(c.endsAt))}` : `à partir de ${start}`;
}

function isPast(c: PartenariatCreneauRecord, now: number): boolean {
  return new Date(c.endsAt || c.startsAt).getTime() < now;
}

function splitLocal(iso: string | null): { date: string; time: string } {
  const v = isoToDateTimeLocal(iso);
  if (!v) return { date: "", time: "" };
  const [date, time] = v.split("T");
  return { date: date || "", time: time || "" };
}

function toIso(date: string, time: string): string | null {
  if (!date || !time) return null;
  const d = new Date(`${date}T${time}`);
  return Number.isFinite(d.getTime()) ? d.toISOString() : null;
}

const inputCls =
  "rounded-xl border border-slate-200 bg-white px-3 py-2.5 text-base text-slate-900 focus:border-sky-400 focus:outline-none focus:ring-2 focus:ring-sky-100 sm:text-sm";
const labelCls = "flex flex-col gap-1 text-xs font-semibold text-slate-600";
const btnPrimary =
  "rounded-xl bg-slate-900 px-4 py-2.5 text-sm font-bold text-white hover:bg-slate-800 disabled:cursor-not-allowed disabled:opacity-50";
const btnSecondary =
  "rounded-xl bg-white px-3 py-2 text-sm font-bold text-slate-700 ring-1 ring-slate-200 hover:bg-slate-50 disabled:cursor-not-allowed disabled:opacity-50";
const btnDanger =
  "rounded-xl bg-white px-3 py-2 text-sm font-bold text-rose-700 ring-1 ring-rose-200 hover:bg-rose-50 disabled:cursor-not-allowed disabled:opacity-50";

export default function PartenariatEspacePartenaireClient({ token, initialSpace }: Props) {
  const [space, setSpace] = useState<PartenariatPartnerSpace>(initialSpace);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const [form, setForm] = useState<FormState | null>(null);
  const [formError, setFormError] = useState<string | null>(null);
  const [cancelTarget, setCancelTarget] = useState<{ id: string; reason: string } | null>(null);
  const [moveTargets, setMoveTargets] = useState<Record<string, string>>({});
  const [schoolLogoFailed, setSchoolLogoFailed] = useState(false);
  const schoolLogoRef = useRef<HTMLImageElement>(null);
  // Une erreur de chargement survenue avant l’hydratation ne déclenche pas onError : on la rattrape ici.
  useEffect(() => {
    const img = schoolLogoRef.current;
    if (img && img.complete && img.naturalWidth === 0) setSchoolLogoFailed(true);
  }, []);

  const label = space.creneauxLabel || "Créneau";
  const labelLower = label.toLowerCase();
  const labels = plural(label);
  const labelsLower = labels.toLowerCase();
  const apiUrl = `/api/partenariats/public/partenaire/${encodeURIComponent(token)}`;

  const { upcoming, archived } = useMemo(() => {
    const t = Date.now();
    const sorted = [...space.creneaux].sort(
      (a, b) => new Date(a.startsAt).getTime() - new Date(b.startsAt).getTime(),
    );
    return {
      upcoming: sorted.filter((c) => c.status === "ouvert" && !isPast(c, t)),
      archived: sorted.filter((c) => c.status !== "ouvert" || isPast(c, t)).reverse(),
    };
  }, [space.creneaux]);

  /** Créneaux ouverts, à venir, avec au moins une place libre. */
  const moveCandidates = useMemo(
    () => upcoming.filter((c) => c.eleves.length < c.places),
    [upcoming],
  );

  async function reload() {
    const res = await fetch(apiUrl, { cache: "no-store" });
    const data = (await res.json().catch(() => ({}))) as { space?: PartenariatPartnerSpace; error?: string };
    if (!res.ok || !data.space) throw new Error(data.error || "Impossible de recharger les données.");
    setSpace(data.space);
  }

  /** Envoie une action ; renvoie true si elle a réussi. */
  async function send(key: string, body: Record<string, unknown>, okMessage: string): Promise<boolean> {
    setBusy(key);
    setError(null);
    setInfo(null);
    try {
      const res = await fetch(apiUrl, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const data = (await res.json().catch(() => ({}))) as { ok?: boolean; notified?: number; error?: string };
      if (!res.ok || !data.ok) throw new Error(data.error || "L’action n’a pas pu être enregistrée.");
      const n = Number(data.notified || 0);
      setInfo(n > 0 ? `${okMessage} ${n} famille${n > 1 ? "s" : ""} prévenue${n > 1 ? "s" : ""}.` : okMessage);
      try {
        await reload();
      } catch (e) {
        setError(e instanceof Error ? e.message : String(e));
      }
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    } finally {
      setBusy(null);
    }
  }

  function openCreate(from?: PartenariatCreneauRecord) {
    const s = from ? splitLocal(from.startsAt) : { date: "", time: "" };
    const e = from ? splitLocal(from.endsAt) : { date: "", time: "" };
    setForm({
      mode: "create",
      creneauId: null,
      // Duplication : on garde les heures, lieu, places et notes ; la date est à choisir.
      date: "",
      start: s.time,
      end: e.time,
      places: from ? String(from.places) : "1",
      location: from?.location || "",
      notes: from?.notes || "",
      placed: 0,
    });
    setFormError(null);
    setCancelTarget(null);
    scrollToForm();
  }

  function openEdit(c: PartenariatCreneauRecord) {
    const s = splitLocal(c.startsAt);
    const e = splitLocal(c.endsAt);
    setForm({
      mode: "edit",
      creneauId: c.id,
      date: s.date,
      start: s.time,
      end: e.time,
      places: String(c.places),
      location: c.location || "",
      notes: c.notes || "",
      placed: c.eleves.length,
    });
    setFormError(null);
    setCancelTarget(null);
    scrollToForm();
  }

  function scrollToForm() {
    if (typeof window === "undefined") return;
    window.setTimeout(() => {
      document.getElementById("creneau-form")?.scrollIntoView({ behavior: "smooth", block: "start" });
    }, 50);
  }

  async function submitForm(e: React.FormEvent) {
    e.preventDefault();
    if (!form) return;
    setFormError(null);
    const startsAt = toIso(form.date, form.start);
    if (!startsAt) {
      setFormError("Indiquez la date et l’heure de début.");
      return;
    }
    let endsAt: string | null = null;
    if (form.end) {
      endsAt = toIso(form.date, form.end);
      if (!endsAt || new Date(endsAt).getTime() <= new Date(startsAt).getTime()) {
        setFormError("L’heure de fin doit être après l’heure de début.");
        return;
      }
    }
    const places = Number.parseInt(form.places, 10);
    if (!Number.isFinite(places) || places < 1 || places > 500) {
      setFormError("Le nombre d’élèves doit être compris entre 1 et 500.");
      return;
    }
    if (form.mode === "edit" && places < form.placed) {
      setFormError(
        `${form.placed} élève${form.placed > 1 ? "s sont déjà placés" : " est déjà placé"} : déplacez-en avant de réduire le nombre de places.`,
      );
      return;
    }
    const common = {
      startsAt,
      endsAt,
      places,
      location: form.location.trim(),
      notes: form.notes.trim(),
    };
    const ok =
      form.mode === "create"
        ? await send("form", { action: "creneau_create", ...common }, `${label} ajouté.`)
        : await send("form", { action: "creneau_update", creneauId: form.creneauId, ...common }, `${label} modifié.`);
    if (ok) setForm(null);
  }

  async function confirmCancel() {
    if (!cancelTarget) return;
    const reason = cancelTarget.reason.trim();
    const ok = await send(
      `cancel-${cancelTarget.id}`,
      { action: "creneau_cancel", creneauId: cancelTarget.id, ...(reason ? { reason } : {}) },
      `${label} annulé.`,
    );
    if (ok) setCancelTarget(null);
  }

  async function moveEleve(inscriptionId: string, name: string) {
    const target = moveTargets[inscriptionId];
    if (!target) return;
    const ok = await send(
      `move-${inscriptionId}`,
      { action: "placer", inscriptionId, creneauId: target },
      `${name} a été déplacé(e).`,
    );
    if (ok) setMoveTargets((m) => ({ ...m, [inscriptionId]: "" }));
  }

  const formBlock = form ? (
    <section
      id="creneau-form"
      className="mt-6 scroll-mt-4 rounded-2xl bg-white p-5 shadow-md ring-1 ring-sky-200"
    >
      <h2 className="text-lg font-black text-slate-900">
        {form.mode === "create" ? `Nouveau ${labelLower}` : `Modifier le ${labelLower}`}
      </h2>
      {form.mode === "edit" && form.placed > 0 ? (
        <p className="mt-2 rounded-xl bg-amber-50 px-3 py-2 text-sm text-amber-900">
          {form.placed} élève{form.placed > 1 ? "s sont placés" : " est placé"} sur ce {labelLower}. Si vous
          changez l’horaire ou le lieu, leur famille recevra un e-mail.
        </p>
      ) : null}
      <form onSubmit={(e) => void submitForm(e)} className="mt-4 space-y-4">
        <div className="grid gap-3 sm:grid-cols-3">
          <label className={labelCls}>
            Date *
            <input
              type="date"
              required
              value={form.date}
              onChange={(e) => setForm({ ...form, date: e.target.value })}
              className={inputCls}
            />
          </label>
          <label className={labelCls}>
            Heure de début *
            <input
              type="time"
              required
              value={form.start}
              onChange={(e) => setForm({ ...form, start: e.target.value })}
              className={inputCls}
            />
          </label>
          <label className={labelCls}>
            Heure de fin (facultatif)
            <input
              type="time"
              value={form.end}
              onChange={(e) => setForm({ ...form, end: e.target.value })}
              className={inputCls}
            />
          </label>
        </div>
        <div className="grid gap-3 sm:grid-cols-3">
          <label className={labelCls}>
            Nombre d’élèves *
            <input
              type="number"
              inputMode="numeric"
              min={Math.max(1, form.placed)}
              max={500}
              required
              value={form.places}
              onChange={(e) => setForm({ ...form, places: e.target.value })}
              className={inputCls}
            />
          </label>
          <label className={`${labelCls} sm:col-span-2`}>
            Lieu
            <input
              type="text"
              maxLength={300}
              value={form.location}
              onChange={(e) => setForm({ ...form, location: e.target.value })}
              placeholder="Ex. aérodrome, hangar 2"
              className={inputCls}
            />
          </label>
        </div>
        <label className={labelCls}>
          Notes pour les familles
          <textarea
            maxLength={1000}
            rows={3}
            value={form.notes}
            onChange={(e) => setForm({ ...form, notes: e.target.value })}
            placeholder="Ex. arriver 15 minutes avant, prévoir une pièce d’identité"
            className={inputCls}
          />
        </label>
        {formError ? (
          <p role="alert" className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-800">
            {formError}
          </p>
        ) : null}
        <div className="flex flex-wrap gap-2">
          <button type="submit" disabled={busy !== null} className={btnPrimary}>
            {busy === "form" ? "Enregistrement…" : form.mode === "create" ? "Ajouter" : "Enregistrer"}
          </button>
          <button
            type="button"
            disabled={busy === "form"}
            onClick={() => {
              setForm(null);
              setFormError(null);
            }}
            className={btnSecondary}
          >
            Fermer
          </button>
        </div>
      </form>
    </section>
  ) : null;

  function renderCreneau(c: PartenariatCreneauRecord, active: boolean) {
    const full = c.eleves.length >= c.places;
    const cancelling = cancelTarget?.id === c.id;
    const otherTargets = moveCandidates.filter((t) => t.id !== c.id);
    return (
      <li
        key={c.id}
        className={`rounded-2xl bg-white/90 p-4 shadow-sm ring-1 sm:p-5 ${
          c.status === "annule" ? "ring-rose-200" : "ring-slate-200/80"
        }`}
      >
        <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="min-w-0">
            <p className="text-base font-black text-slate-900">{formatDay(c.startsAt)}</p>
            <p className="text-sm font-semibold text-slate-700">{formatHours(c)}</p>
            {c.location ? <p className="mt-1 text-sm text-slate-600">Lieu : {c.location}</p> : null}
            {c.notes ? <p className="mt-1 whitespace-pre-wrap text-sm text-slate-500">{c.notes}</p> : null}
            {c.status === "annule" ? (
              <p className="mt-2 text-sm font-semibold text-rose-700">
                Annulé{c.cancelReason ? ` — ${c.cancelReason}` : ""}
              </p>
            ) : null}
          </div>
          <span
            className={`self-start rounded-lg px-2.5 py-1 text-sm font-black ${
              c.status === "annule"
                ? "bg-rose-50 text-rose-700"
                : full
                  ? "bg-emerald-50 text-emerald-800"
                  : "bg-sky-50 text-sky-800"
            }`}
          >
            {c.eleves.length} / {c.places} {c.places > 1 ? "places" : "place"}
          </span>
        </div>

        {c.eleves.length > 0 ? (
          <ul className="mt-3 divide-y divide-slate-100 rounded-xl bg-slate-50">
            {c.eleves.map((el) => {
              const moving = busy === `move-${el.inscriptionId}`;
              return (
                <li key={el.inscriptionId} className="flex flex-col gap-2 px-3 py-2 sm:flex-row sm:items-center sm:justify-between">
                  <p className="text-sm text-slate-900">
                    <span className="font-bold">{el.name}</span>
                    {el.classe ? <span className="text-slate-500"> · {el.classe}</span> : null}
                  </p>
                  {active ? (
                    otherTargets.length > 0 ? (
                      <div className="flex flex-wrap items-center gap-2">
                        <select
                          aria-label={`Déplacer ${el.name} vers un autre ${labelLower}`}
                          value={moveTargets[el.inscriptionId] || ""}
                          onChange={(e) =>
                            setMoveTargets((m) => ({ ...m, [el.inscriptionId]: e.target.value }))
                          }
                          disabled={busy !== null}
                          className="max-w-full rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-sm"
                        >
                          <option value="">Déplacer vers…</option>
                          {otherTargets.map((t) => (
                            <option key={t.id} value={t.id}>
                              {capitalize(shortFmt.format(new Date(t.startsAt)))} ({t.places - t.eleves.length}{" "}
                              libre{t.places - t.eleves.length > 1 ? "s" : ""})
                            </option>
                          ))}
                        </select>
                        <button
                          type="button"
                          disabled={busy !== null || !moveTargets[el.inscriptionId]}
                          onClick={() => void moveEleve(el.inscriptionId, el.name)}
                          className={btnSecondary}
                        >
                          {moving ? "Déplacement…" : "Déplacer"}
                        </button>
                      </div>
                    ) : (
                      <span className="text-xs text-slate-400">Aucun autre {labelLower} avec de la place</span>
                    )
                  ) : null}
                </li>
              );
            })}
          </ul>
        ) : (
          <p className="mt-3 text-sm text-slate-500">Aucun élève placé pour l’instant.</p>
        )}
        {active && c.eleves.length > 0 ? (
          <p className="mt-2 text-xs text-slate-500">La famille est prévenue par e-mail quand un élève est déplacé.</p>
        ) : null}

        <div className="mt-3 flex flex-wrap gap-2">
          {active ? (
            <>
              <button type="button" disabled={busy !== null} onClick={() => openEdit(c)} className={btnSecondary}>
                Modifier
              </button>
              <button
                type="button"
                disabled={busy !== null}
                onClick={() => setCancelTarget(cancelling ? null : { id: c.id, reason: "" })}
                className={btnDanger}
              >
                Annuler ce {labelLower}
              </button>
            </>
          ) : null}
          <button type="button" disabled={busy !== null} onClick={() => openCreate(c)} className={btnSecondary}>
            Dupliquer
          </button>
        </div>

        {cancelling ? (
          <div className="mt-3 rounded-xl bg-rose-50 p-3 ring-1 ring-rose-200">
            <p className="text-sm font-bold text-rose-900">Confirmer l’annulation ?</p>
            <p className="mt-1 text-sm text-rose-900">
              {c.eleves.length > 0
                ? `Les familles des ${c.eleves.length} élève${c.eleves.length > 1 ? "s" : ""} placé${
                    c.eleves.length > 1 ? "s" : ""
                  } seront prévenues par e-mail et ${c.eleves.length > 1 ? "les élèves redeviendront" : "l’élève redeviendra"} « à placer ».`
                : `Aucun élève n’est placé sur ce ${labelLower}.`}
            </p>
            <label className={`${labelCls} mt-3 text-rose-900`}>
              Motif (facultatif)
              <input
                type="text"
                maxLength={500}
                value={cancelTarget.reason}
                onChange={(e) => setCancelTarget({ id: c.id, reason: e.target.value })}
                placeholder="Ex. météo défavorable, instructeur indisponible"
                className={inputCls}
              />
            </label>
            <div className="mt-3 flex flex-wrap gap-2">
              <button
                type="button"
                disabled={busy !== null}
                onClick={() => void confirmCancel()}
                className="rounded-xl bg-rose-700 px-4 py-2.5 text-sm font-bold text-white hover:bg-rose-800 disabled:cursor-not-allowed disabled:opacity-50"
              >
                {busy === `cancel-${c.id}` ? "Annulation…" : "Oui, annuler"}
              </button>
              <button
                type="button"
                disabled={busy === `cancel-${c.id}`}
                onClick={() => setCancelTarget(null)}
                className={btnSecondary}
              >
                Non, garder
              </button>
            </div>
          </div>
        ) : null}
      </li>
    );
  }

  return (
    <div className="partenariats-public min-h-screen bg-[radial-gradient(1000px_500px_at_0%_0%,#dbeafe_0%,transparent_50%),linear-gradient(180deg,#f8fafc,#eef2ff)]">
      <div className="mx-auto max-w-3xl px-4 py-8 sm:py-12">
        {!schoolLogoFailed ? (
          // eslint-disable-next-line @next/next/no-img-element
          <img
            ref={schoolLogoRef}
            src="/api/site/header-logo"
            alt={space.schoolName || "Logo de l’établissement"}
            className="h-14 w-auto max-w-[200px] object-contain object-left sm:h-16"
            onError={() => setSchoolLogoFailed(true)}
          />
        ) : null}

        <header className="mt-4 space-y-1">
          <p className="text-xs font-bold uppercase tracking-[0.16em] text-sky-800/80">
            Espace partenaire{space.schoolName ? ` · ${space.schoolName}` : ""}
          </p>
          <h1 className="text-2xl font-semibold text-slate-900 sm:text-3xl">{space.offreTitle}</h1>
          {space.partnerLabel ? <p className="text-base text-slate-600">{space.partnerLabel}</p> : null}
        </header>

        <section className="mt-6 grid gap-3 sm:grid-cols-2">
          <div className="rounded-2xl bg-white/90 p-4 shadow-sm ring-1 ring-slate-200/80">
            <p className="text-xs font-black uppercase tracking-wide text-slate-500">Élèves sans {labelLower}</p>
            <p className="mt-1 text-2xl font-black text-slate-900">{space.elevesSansCreneau}</p>
            <p className="text-xs text-slate-500">Élèves validés qui attendent encore un {labelLower}.</p>
          </div>
          <div className="flex items-center rounded-2xl bg-white/90 p-4 shadow-sm ring-1 ring-slate-200/80">
            <button
              type="button"
              disabled={busy !== null}
              onClick={() => openCreate()}
              className={`${btnPrimary} w-full py-3 text-base`}
            >
              + Ajouter un {labelLower}
            </button>
          </div>
        </section>

        {error ? (
          <p role="alert" className="mt-4 rounded-xl bg-rose-50 px-4 py-3 text-sm font-semibold text-rose-800">
            {error}
          </p>
        ) : null}
        {info ? (
          <p role="status" className="mt-4 rounded-xl bg-emerald-50 px-4 py-3 text-sm font-semibold text-emerald-900">
            {info}
          </p>
        ) : null}

        {formBlock}

        <section className="mt-8">
          <h2 className="text-lg font-black text-slate-900">
            {labels} à venir <span className="text-slate-400">({upcoming.length})</span>
          </h2>
          {upcoming.length === 0 ? (
            <p className="mt-3 rounded-2xl bg-white/90 p-5 text-sm text-slate-600 shadow-sm ring-1 ring-slate-200/80">
              Aucun {labelLower} à venir. Utilisez « Ajouter un {labelLower} » pour en proposer.
            </p>
          ) : (
            <ul className="mt-3 space-y-3">{upcoming.map((c) => renderCreneau(c, true))}</ul>
          )}
        </section>

        {archived.length > 0 ? (
          <details className="mt-8 group">
            <summary className="cursor-pointer select-none text-sm font-bold text-slate-600 hover:text-slate-900">
              {labels} passés ou annulés ({archived.length})
            </summary>
            <ul className="mt-3 space-y-3">{archived.map((c) => renderCreneau(c, false))}</ul>
          </details>
        ) : null}

        <p className="mt-10 text-center text-xs text-slate-400">
          Ce lien est personnel : ne le partagez qu’avec les personnes de votre structure qui gèrent les {labelsLower}.
        </p>
      </div>
    </div>
  );
}
