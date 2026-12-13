"use client";

import { useState, useEffect, useRef } from "react";
import {
  PARTENARIAT_PAYMENT_LABELS,
  formatDeadline,
  formatTarifLine,
  niveauLabel,
  type PartenariatFamilyDossier,
} from "@/app/lib/partenariats-types";

type Props = { token: string; dossier: PartenariatFamilyDossier };

const TZ = "Europe/Paris";

function formatDate(iso: string): string {
  return new Date(iso).toLocaleString("fr-FR", {
    timeZone: TZ,
    weekday: "long",
    day: "numeric",
    month: "long",
    year: "numeric",
  });
}

function formatTime(iso: string): string {
  return new Date(iso).toLocaleString("fr-FR", { timeZone: TZ, hour: "2-digit", minute: "2-digit" });
}

function formatDay(iso: string): string {
  return new Date(iso).toLocaleString("fr-FR", { timeZone: TZ, day: "numeric", month: "numeric", year: "numeric" });
}

/** « mardi 3 mars 2026, 14:00 – 16:00 » (date de fin affichée si autre jour). */
function formatRange(startsAt: string, endsAt: string | null): string {
  const start = `${formatDate(startsAt)}, ${formatTime(startsAt)}`;
  if (!endsAt) return start;
  const sameDay = formatDay(startsAt) === formatDay(endsAt);
  return sameDay ? `${start} – ${formatTime(endsAt)}` : `${start} → ${formatDate(endsAt)}, ${formatTime(endsAt)}`;
}

function isPast(startsAt: string, endsAt: string | null): boolean {
  return new Date(endsAt || startsAt).getTime() < Date.now();
}

const STATUS_DISPLAY: Record<
  PartenariatFamilyDossier["inscription"]["status"],
  { title: string; text: string; className: string }
> = {
  soumise: {
    title: "En attente de validation",
    text: "Votre demande a bien été reçue. L’établissement va l’examiner ; vous serez prévenu(e) par e-mail.",
    className: "bg-amber-50 text-amber-900 ring-amber-200",
  },
  validee: {
    title: "Inscription validée",
    text: "L’inscription de votre enfant est confirmée.",
    className: "bg-emerald-50 text-emerald-900 ring-emerald-200",
  },
  refusee: {
    title: "Inscription non retenue",
    text: "L’établissement n’a pas pu retenir cette inscription. N’hésitez pas à le contacter pour en savoir plus.",
    className: "bg-rose-50 text-rose-900 ring-rose-200",
  },
  annulee: {
    title: "Inscription annulée",
    text: "Cette inscription a été annulée. Contactez l’établissement en cas de question.",
    className: "bg-slate-100 text-slate-800 ring-slate-200",
  },
};

const card = "rounded-2xl bg-white/95 p-5 shadow-sm ring-1 ring-slate-200/80";
const cardTitle = "text-base font-semibold text-slate-900";

export default function PartenariatDossierFamilleClient({ token, dossier: initial }: Props) {
  const [dossier, setDossier] = useState(initial);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<string | null>(null);
  const [showChoices, setShowChoices] = useState(false);
  const [schoolLogoFailed, setSchoolLogoFailed] = useState(false);
  const schoolLogoRef = useRef<HTMLImageElement>(null);
  // Une erreur de chargement survenue avant l’hydratation ne déclenche pas onError : on la rattrape ici.
  useEffect(() => {
    const img = schoolLogoRef.current;
    if (img && img.complete && img.naturalWidth === 0) setSchoolLogoFailed(true);
  }, []);

  const { offre, inscription, evenements, etapes, creneau } = dossier;
  const status = STATUS_DISPLAY[inscription.status];
  const slotLabel = offre.creneauxLabel?.trim() || "Créneau";
  const slotLower = slotLabel.toLowerCase();
  const deadline = formatDeadline(offre.creneauxChangeDeadlineHours);

  async function send(body: { action: "choisir"; creneauId: string } | { action: "liberer" }, key: string) {
    setBusy(key);
    setError(null);
    setSuccess(null);
    try {
      const res = await fetch(`/api/partenariats/public/dossier/${encodeURIComponent(token)}`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
        cache: "no-store",
      });
      const data = (await res.json().catch(() => ({}))) as { error?: string; dossier?: PartenariatFamilyDossier | null };
      if (!res.ok || !data.dossier) throw new Error(data.error || "L’opération n’a pas pu aboutir. Réessayez.");
      setDossier(data.dossier);
      setShowChoices(false);
      setSuccess(body.action === "choisir" ? "C’est enregistré." : `Le ${slotLower} a été libéré.`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
    }
  }

  function liberer() {
    if (!window.confirm(`Libérer ce ${slotLower} ? La place sera rendue disponible pour un autre élève.`)) return;
    void send({ action: "liberer" }, "liberer");
  }

  const hasContact = offre.contactName || offre.contactRole || offre.contactEmail || offre.contactPhone;
  const showList = dossier.canChooseCreneau && (!creneau || showChoices);

  return (
    <div className="min-h-screen bg-[radial-gradient(1000px_500px_at_0%_0%,#dbeafe_0%,transparent_50%),linear-gradient(180deg,#f8fafc,#eef2ff)]">
      <div className="mx-auto max-w-2xl px-4 py-6 sm:py-10">
        {!schoolLogoFailed ? (
          // eslint-disable-next-line @next/next/no-img-element
          <img
            ref={schoolLogoRef}
            src="/api/site/header-logo"
            alt={dossier.schoolName || "Logo de l’établissement"}
            className="h-12 w-auto max-w-[180px] object-contain object-left sm:h-14"
            onError={() => setSchoolLogoFailed(true)}
          />
        ) : null}

        <header className="mt-4 flex items-start gap-4">
          {offre.logoUrl ? (
            // eslint-disable-next-line @next/next/no-img-element
            <img
              src={offre.logoUrl}
              alt=""
              className="h-16 w-16 shrink-0 rounded-2xl bg-white object-contain p-2 shadow-sm ring-1 ring-slate-200"
            />
          ) : null}
          <div className="min-w-0 space-y-1">
            <p className="text-xs font-bold uppercase tracking-[0.16em] text-sky-800/80">{dossier.schoolName}</p>
            <h1 className="text-2xl font-semibold text-slate-900 sm:text-3xl">{offre.title}</h1>
            <p className="text-sm text-slate-600">
              Dossier de{" "}
              <strong className="text-slate-900">
                {inscription.eleveFirstName} {inscription.eleveLastName}
              </strong>
              {inscription.eleveNiveau ? ` · ${niveauLabel(inscription.eleveNiveau)}` : ""}
              {inscription.eleveClasse ? ` · ${inscription.eleveClasse}` : ""}
            </p>
          </div>
        </header>

        <div aria-live="polite" className="mt-4 space-y-2">
          {error ? (
            <p role="alert" className="rounded-xl bg-rose-50 px-4 py-3 text-sm font-medium text-rose-900 ring-1 ring-rose-200">
              {error}
            </p>
          ) : null}
          {success ? (
            <p className="rounded-xl bg-emerald-50 px-4 py-3 text-sm font-medium text-emerald-900 ring-1 ring-emerald-200">
              {success}
            </p>
          ) : null}
        </div>

        <div className="mt-4 space-y-4">
          {/* Statut */}
          <section className={`rounded-2xl p-5 ring-1 ${status.className}`} aria-labelledby="dossier-statut">
            <h2 id="dossier-statut" className="text-lg font-semibold">
              {status.title}
            </h2>
            <p className="mt-1 text-sm leading-relaxed">{status.text}</p>
            <p className="mt-2 text-xs opacity-80">Demande envoyée le {formatDate(inscription.createdAt)}.</p>
          </section>

          {/* Paiement */}
          <section className={card} aria-labelledby="dossier-paiement">
            <h2 id="dossier-paiement" className={cardTitle}>
              Paiement
            </h2>
            <p className="mt-2 text-sm text-slate-700">
              État :{" "}
              <span
                className={`rounded-md px-2 py-0.5 text-sm font-semibold ${
                  inscription.paymentStatus === "en_attente"
                    ? "bg-amber-50 text-amber-900"
                    : "bg-emerald-50 text-emerald-900"
                }`}
              >
                {PARTENARIAT_PAYMENT_LABELS[inscription.paymentStatus]}
              </span>
            </p>
            {inscription.refundStatus ? (
              <p className="mt-2 text-sm text-slate-700">
                Remboursement{inscription.refundLabel ? ` de ${inscription.refundLabel}` : ""} :{" "}
                <strong>{inscription.refundStatus === "verse" ? "versé" : "prévu, en cours de versement"}</strong>
              </p>
            ) : null}
            {offre.tarifs.length > 0 ? (
              <div className="mt-3">
                <p className="text-xs font-bold uppercase tracking-wide text-slate-500">Tarifs</p>
                <ul className="mt-1 space-y-1 text-sm text-slate-700">
                  {offre.tarifs.map((t, i) => (
                    <li key={i}>
                      {formatTarifLine(t)}
                      {t.note ? <span className="block text-xs text-slate-500">{t.note}</span> : null}
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </section>

          {/* Créneau */}
          {offre.creneauxEnabled ? (
            <section className={card} aria-labelledby="dossier-creneau">
              <h2 id="dossier-creneau" className={cardTitle}>
                {slotLabel}
              </h2>
              {inscription.status === "soumise" ? (
                <p className="mt-2 text-sm text-slate-600">
                  Vous pourrez choisir le {slotLower} de votre enfant ici dès que l’inscription aura été validée.
                </p>
              ) : null}

              {creneau ? (
                <div className="mt-3 rounded-xl bg-sky-50 p-4 ring-1 ring-sky-200">
                  <p className="text-xs font-bold uppercase tracking-wide text-sky-800">Votre {slotLower}</p>
                  <p className="mt-1 text-sm font-semibold text-slate-900 first-letter:uppercase">
                    {formatRange(creneau.startsAt, creneau.endsAt)}
                  </p>
                  {creneau.location ? <p className="text-sm text-slate-700">Lieu : {creneau.location}</p> : null}
                  {creneau.notes ? <p className="mt-1 whitespace-pre-wrap text-sm text-slate-600">{creneau.notes}</p> : null}
                  {creneau.canChange ? (
                    <div className="mt-3 flex flex-wrap gap-2">
                      {dossier.canChooseCreneau ? (
                        <button
                          type="button"
                          onClick={() => setShowChoices((v) => !v)}
                          disabled={busy !== null}
                          aria-expanded={showChoices}
                          className="rounded-xl bg-sky-700 px-4 py-2.5 text-sm font-semibold text-white hover:bg-sky-800 disabled:opacity-60"
                        >
                          {showChoices ? "Garder ce créneau" : "Changer"}
                        </button>
                      ) : null}
                      <button
                        type="button"
                        onClick={liberer}
                        disabled={busy !== null}
                        className="rounded-xl bg-white px-4 py-2.5 text-sm font-semibold text-rose-800 ring-1 ring-rose-200 hover:bg-rose-50 disabled:opacity-60"
                      >
                        {busy === "liberer" ? "Libération…" : "Libérer"}
                      </button>
                    </div>
                  ) : !isPast(creneau.startsAt, creneau.endsAt) ? (
                    <p className="mt-3 text-sm text-slate-600">
                      Ce {slotLower} est trop proche pour être modifié en ligne. Pour tout changement, contactez
                      l’établissement.
                    </p>
                  ) : null}
                </div>
              ) : inscription.status === "validee" && !dossier.canChooseCreneau ? (
                <p className="mt-2 text-sm text-slate-600">
                  Aucun {slotLower} n’est attribué pour le moment. L’établissement vous tiendra informé(e).
                </p>
              ) : null}

              {showList ? (
                <div className="mt-4">
                  <p className="text-sm font-semibold text-slate-900">
                    {creneau ? `Choisir un autre ${slotLower}` : `Choisissez un ${slotLower}`}
                  </p>
                  {dossier.creneauxDisponibles.length === 0 ? (
                    <p className="mt-2 text-sm text-slate-600">
                      Aucun {slotLower} disponible pour le moment. Revenez plus tard ou contactez l’établissement.
                    </p>
                  ) : (
                    <ul className="mt-2 space-y-2">
                      {dossier.creneauxDisponibles.map((c) => (
                        <li
                          key={c.id}
                          className="flex flex-col gap-2 rounded-xl p-3 ring-1 ring-slate-200 sm:flex-row sm:items-center sm:justify-between"
                        >
                          <div className="min-w-0 text-sm">
                            <p className="font-semibold text-slate-900 first-letter:uppercase">
                              {formatRange(c.startsAt, c.endsAt)}
                            </p>
                            {c.location ? <p className="text-slate-700">Lieu : {c.location}</p> : null}
                            {c.notes ? <p className="whitespace-pre-wrap text-slate-600">{c.notes}</p> : null}
                            <p className="text-xs text-slate-500">
                              {c.placesRemaining} place{c.placesRemaining > 1 ? "s" : ""} restante
                              {c.placesRemaining > 1 ? "s" : ""}
                            </p>
                          </div>
                          <button
                            type="button"
                            onClick={() => void send({ action: "choisir", creneauId: c.id }, c.id)}
                            disabled={busy !== null}
                            aria-label={`Choisir le ${slotLower} du ${formatRange(c.startsAt, c.endsAt)}`}
                            className="shrink-0 rounded-xl bg-sky-700 px-4 py-2.5 text-sm font-semibold text-white hover:bg-sky-800 disabled:opacity-60"
                          >
                            {busy === c.id ? "Enregistrement…" : "Choisir"}
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                </div>
              ) : null}

              {inscription.status === "validee" || inscription.status === "soumise" ? (
                <p className="mt-3 text-xs text-slate-500">
                  Vous pouvez changer ou libérer le {slotLower} jusqu’à {deadline} avant son début. Ensuite,
                  contactez l’établissement.
                </p>
              ) : null}
            </section>
          ) : null}

          {/* Réunions et événements */}
          {evenements.length > 0 ? (
            <section className={card} aria-labelledby="dossier-evenements">
              <h2 id="dossier-evenements" className={cardTitle}>
                Réunions et rendez-vous
              </h2>
              <ul className="mt-3 space-y-3">
                {evenements.map((ev) => {
                  const past = isPast(ev.startsAt, ev.endsAt);
                  return (
                    <li key={ev.id} className={`rounded-xl p-3 ring-1 ring-slate-200 ${past ? "bg-slate-50 opacity-60" : ""}`}>
                      <p className="text-sm font-semibold text-slate-900">
                        {ev.title}
                        {past ? <span className="ml-2 text-xs font-normal text-slate-500">(passé)</span> : null}
                      </p>
                      <p className="text-sm text-slate-700 first-letter:uppercase">{formatRange(ev.startsAt, ev.endsAt)}</p>
                      {ev.location ? <p className="text-sm text-slate-700">Lieu : {ev.location}</p> : null}
                      {ev.notes ? <p className="mt-1 whitespace-pre-wrap text-sm text-slate-600">{ev.notes}</p> : null}
                    </li>
                  );
                })}
              </ul>
            </section>
          ) : null}

          {/* Étapes du parcours */}
          {etapes.length > 0 ? (
            <section className={card} aria-labelledby="dossier-etapes">
              <h2 id="dossier-etapes" className={cardTitle}>
                Les étapes
              </h2>
              <ol className="mt-4">
                {etapes.map((et, i) => {
                  const last = i === etapes.length - 1;
                  const dot =
                    et.state === "passee"
                      ? "bg-emerald-600 text-white"
                      : et.state === "en_cours"
                        ? "bg-sky-700 text-white ring-4 ring-sky-100"
                        : "bg-white text-slate-400 ring-2 ring-slate-300";
                  return (
                    <li key={et.id} className="relative flex gap-3 pb-5 last:pb-0">
                      {!last ? (
                        <span aria-hidden className="absolute left-[13px] top-7 h-[calc(100%-1.75rem)] w-0.5 bg-slate-200" />
                      ) : null}
                      <span
                        aria-hidden
                        className={`relative z-10 flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-xs font-bold ${dot}`}
                      >
                        {et.state === "passee" ? "✓" : i + 1}
                      </span>
                      <div
                        className={`min-w-0 flex-1 ${
                          et.state === "en_cours" ? "rounded-xl bg-sky-50 p-3 ring-1 ring-sky-200" : "pt-0.5"
                        }`}
                      >
                        <p
                          className={`text-sm font-semibold ${
                            et.state === "a_venir" ? "text-slate-600" : "text-slate-900"
                          }`}
                        >
                          {et.title}
                          <span className="sr-only">
                            {et.state === "passee" ? " (terminée)" : et.state === "en_cours" ? " (en cours)" : " (à venir)"}
                          </span>
                          {et.state === "en_cours" ? (
                            <span className="ml-2 rounded-md bg-sky-700 px-1.5 py-0.5 text-[11px] font-bold text-white">
                              En ce moment
                            </span>
                          ) : null}
                        </p>
                        {et.periodLabel ? <p className="text-xs font-medium text-slate-500">{et.periodLabel}</p> : null}
                        {et.description ? (
                          <p className="mt-1 whitespace-pre-wrap text-sm text-slate-600">{et.description}</p>
                        ) : null}
                      </div>
                    </li>
                  );
                })}
              </ol>
            </section>
          ) : null}

          {/* Contacts */}
          {hasContact ? (
            <section className={card} aria-labelledby="dossier-contact">
              <h2 id="dossier-contact" className={cardTitle}>
                Une question ? Contactez l’établissement
              </h2>
              <div className="mt-2 space-y-1 text-sm text-slate-700">
                {offre.contactName ? (
                  <p className="font-semibold text-slate-900">
                    {offre.contactName}
                    {offre.contactRole ? <span className="font-normal text-slate-600"> · {offre.contactRole}</span> : null}
                  </p>
                ) : offre.contactRole ? (
                  <p>{offre.contactRole}</p>
                ) : null}
                {offre.contactEmail ? (
                  <p>
                    <a href={`mailto:${offre.contactEmail}`} className="font-medium text-sky-800 underline">
                      {offre.contactEmail}
                    </a>
                  </p>
                ) : null}
                {offre.contactPhone ? (
                  <p>
                    <a href={`tel:${offre.contactPhone.replace(/\s+/g, "")}`} className="font-medium text-sky-800 underline">
                      {offre.contactPhone}
                    </a>
                  </p>
                ) : null}
              </div>
            </section>
          ) : null}

          <p className="px-1 text-center text-xs text-slate-500">
            Ce lien est personnel : ne le partagez pas.
          </p>
        </div>
      </div>
    </div>
  );
}
