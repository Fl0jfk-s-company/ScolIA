"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import PartenariatAjoutEleves from "@/app/components/partenariats/PartenariatAjoutEleves";
import {
  formatDeadline,
  PARTENARIAT_INSCRIPTION_STATUS_LABELS,
  PARTENARIAT_PAYMENT_LABELS,
  PARTENARIAT_PAYMENT_STATUSES,
  PARTENARIAT_REFUND_LABELS,
  PARTENARIAT_REFUND_STATUSES,
  type PartenariatCreneauRecord,
  type PartenariatEtapeRecord,
  type PartenariatInscriptionRecord,
  type PartenariatOffreRecord,
  type PartenariatPaymentStatus,
  type PartenariatRefundStatus,
} from "@/app/lib/partenariats-types";

type Props = {
  offreId: string;
  offre: PartenariatOffreRecord;
  inscriptions: PartenariatInscriptionRecord[];
  onChanged: () => void;
};

const field = "w-full rounded-xl border border-slate-200 px-3 py-2 text-sm font-medium text-slate-900";
const label = "flex flex-col gap-1 text-xs font-semibold text-slate-600";
const card = "rounded-2xl border border-slate-200 bg-white p-5 space-y-4";

function fmt(iso: string | null): string {
  if (!iso) return "";
  return new Date(iso).toLocaleString("fr-FR", {
    timeZone: "Europe/Paris",
    weekday: "short",
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function fmtTime(iso: string | null): string {
  if (!iso) return "";
  return new Date(iso).toLocaleTimeString("fr-FR", {
    timeZone: "Europe/Paris",
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Parcours d’une offre : calendrier commun, créneaux, suivi des inscrits, liens. */
export default function PartenariatParcoursAdminPanel({ offreId, offre, inscriptions, onChanged }: Props) {
  const [etapes, setEtapes] = useState<PartenariatEtapeRecord[]>([]);
  const [creneaux, setCreneaux] = useState<PartenariatCreneauRecord[]>([]);
  const [currentEtapeId, setCurrentEtapeId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [partnerUrl, setPartnerUrl] = useState<string | null>(null);

  const [etTitle, setEtTitle] = useState("");
  const [etPeriod, setEtPeriod] = useState("");
  const [etDesc, setEtDesc] = useState("");

  const [crStart, setCrStart] = useState("");
  const [crEnd, setCrEnd] = useState("");
  const [crPlaces, setCrPlaces] = useState("2");
  const [crLocation, setCrLocation] = useState("");

  const creneauLabel = offre.creneauxLabel || "Créneau";

  const load = useCallback(async () => {
    try {
      const res = await fetch(`/api/partenariats/offres/${offreId}/parcours`, { cache: "no-store" });
      const data = (await res.json()) as {
        etapes?: PartenariatEtapeRecord[];
        creneaux?: PartenariatCreneauRecord[];
        currentEtapeId?: string | null;
        error?: string;
      };
      if (!res.ok) throw new Error(data.error || "Chargement impossible.");
      setEtapes(data.etapes || []);
      setCreneaux(data.creneaux || []);
      setCurrentEtapeId(data.currentEtapeId ?? null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [offreId]);

  useEffect(() => {
    void load();
  }, [load]);

  async function act(body: Record<string, unknown>, done?: (data: Record<string, unknown>) => void) {
    setBusy(true);
    setError(null);
    setInfo(null);
    try {
      const res = await fetch(`/api/partenariats/offres/${offreId}/parcours`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const data = (await res.json()) as Record<string, unknown> & { error?: string; notified?: number };
      if (!res.ok) throw new Error(data.error || "Action impossible.");
      if (typeof data.notified === "number" && data.notified > 0) {
        setInfo(`${data.notified} famille(s) prévenue(s) par e-mail.`);
      }
      done?.(data);
      await load();
      onChanged();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function patchInscription(body: Record<string, unknown>) {
    setError(null);
    try {
      const res = await fetch(`/api/partenariats/offres/${offreId}/inscriptions`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const data = (await res.json()) as { error?: string };
      if (!res.ok) throw new Error(data.error || "Mise à jour impossible.");
      onChanged();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  async function copy(text: string, what: string) {
    try {
      await navigator.clipboard.writeText(text);
      setInfo(`${what} copié.`);
    } catch {
      window.prompt(`${what} :`, text);
    }
  }

  const validees = useMemo(() => inscriptions.filter((i) => i.status === "validee"), [inscriptions]);
  const suivies = useMemo(() => inscriptions.filter((i) => i.status !== "annulee"), [inscriptions]);
  const now = Date.now();
  const creneauxOuverts = creneaux.filter((c) => c.status === "ouvert");
  const sansCreneau = validees.filter((i) => !i.creneauId);
  const creneauOf = (id: string | null) => (id ? creneaux.find((c) => c.id === id) : undefined);

  return (
    <div className="space-y-4">
      {error ? (
        <p className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-700" role="alert">
          {error}
        </p>
      ) : null}
      {info ? (
        <p className="rounded-xl bg-emerald-50 px-3 py-2 text-sm font-semibold text-emerald-800" role="status">
          {info}
        </p>
      ) : null}

      {/* ─── Suivi des inscrits ─── */}
      <section className={card}>
        <div>
          <h2 className="text-sm font-black text-slate-900">Suivi des familles</h2>
          <p className="text-xs text-slate-500">
            Chaque famille suit son dossier par un lien personnel (envoyé à l’inscription). Ce que vous
            indiquez ici (paiement, remboursement, {creneauLabel.toLowerCase()}) y apparaît aussitôt.
          </p>
        </div>
        <PartenariatAjoutEleves
          offreId={offreId}
          onAdded={(msg) => {
            setInfo(msg);
            onChanged();
          }}
        />
        {validees.length > 0 ? (
          <button
            type="button"
            disabled={busy}
            className="ml-3 text-xs font-bold text-sky-700"
            onClick={() => {
              const n = validees.filter((i) => i.parentEmail).length;
              if (
                !window.confirm(
                  `Envoyer par e-mail le lien du dossier à ${n} famille(s) validée(s) ? Chacune reçoit son lien personnel.`,
                )
              ) {
                return;
              }
              void act({ action: "family_link_send_all" });
            }}
          >
            Envoyer le lien du dossier à toutes les familles validées
          </button>
        ) : null}
        {suivies.length === 0 ? (
          <p className="text-sm text-slate-500">Aucune inscription pour l’instant.</p>
        ) : (
          <div className="overflow-x-auto">
            <table className="min-w-full text-left text-xs">
              <thead className="text-slate-500">
                <tr>
                  <th className="px-2 py-1.5 font-semibold">Élève</th>
                  <th className="px-2 py-1.5 font-semibold">Inscription</th>
                  <th className="px-2 py-1.5 font-semibold">Paiement</th>
                  <th className="px-2 py-1.5 font-semibold">Remboursement</th>
                  {offre.creneauxEnabled ? (
                    <th className="px-2 py-1.5 font-semibold">{creneauLabel}</th>
                  ) : null}
                  <th className="px-2 py-1.5 font-semibold">Lien du dossier</th>
                </tr>
              </thead>
              <tbody>
                {suivies.map((ins) => {
                  const cr = creneauOf(ins.creneauId);
                  return (
                    <tr key={ins.id} className="border-t border-slate-100 align-top">
                      <td className="px-2 py-2">
                        <p className="font-semibold text-slate-900">
                          {ins.eleveFirstName} {ins.eleveLastName}
                        </p>
                        <p className="text-slate-500">{ins.eleveClasse || ins.eleveNiveau || "—"}</p>
                      </td>
                      <td className="px-2 py-2">{PARTENARIAT_INSCRIPTION_STATUS_LABELS[ins.status]}</td>
                      <td className="px-2 py-2">
                        <select
                          aria-label={`Paiement de ${ins.eleveFirstName} ${ins.eleveLastName}`}
                          className="rounded-lg border border-slate-200 px-2 py-1"
                          value={ins.paymentStatus}
                          onChange={(e) =>
                            void patchInscription({
                              inscriptionId: ins.id,
                              paymentStatus: e.target.value as PartenariatPaymentStatus,
                            })
                          }
                        >
                          {PARTENARIAT_PAYMENT_STATUSES.map((s) => (
                            <option key={s} value={s}>
                              {PARTENARIAT_PAYMENT_LABELS[s]}
                            </option>
                          ))}
                        </select>
                      </td>
                      <td className="px-2 py-2 space-y-1">
                        <select
                          aria-label={`Remboursement de ${ins.eleveFirstName} ${ins.eleveLastName}`}
                          className="rounded-lg border border-slate-200 px-2 py-1"
                          value={ins.refundStatus}
                          onChange={(e) =>
                            void patchInscription({
                              inscriptionId: ins.id,
                              refundStatus: e.target.value as PartenariatRefundStatus,
                            })
                          }
                        >
                          {PARTENARIAT_REFUND_STATUSES.map((s) => (
                            <option key={s || "aucun"} value={s}>
                              {PARTENARIAT_REFUND_LABELS[s]}
                            </option>
                          ))}
                        </select>
                        {ins.refundStatus ? (
                          <input
                            aria-label="Montant du remboursement"
                            className="block w-24 rounded-lg border border-slate-200 px-2 py-1"
                            defaultValue={ins.refundLabel}
                            placeholder="50 €"
                            onBlur={(e) => {
                              if (e.target.value !== ins.refundLabel) {
                                void patchInscription({ inscriptionId: ins.id, refundLabel: e.target.value });
                              }
                            }}
                          />
                        ) : null}
                      </td>
                      {offre.creneauxEnabled ? (
                        <td className="px-2 py-2">
                          {ins.status === "validee" ? (
                            <select
                              aria-label={`${creneauLabel} de ${ins.eleveFirstName} ${ins.eleveLastName}`}
                              className="max-w-[14rem] rounded-lg border border-slate-200 px-2 py-1"
                              value={ins.creneauId || ""}
                              disabled={busy}
                              onChange={(e) =>
                                void act({
                                  action: "placer",
                                  inscriptionId: ins.id,
                                  creneauId: e.target.value || null,
                                })
                              }
                            >
                              <option value="">— À placer —</option>
                              {creneauxOuverts.map((c) => (
                                <option
                                  key={c.id}
                                  value={c.id}
                                  disabled={c.id !== ins.creneauId && c.eleves.length >= c.places}
                                >
                                  {fmt(c.startsAt)} ({c.eleves.length}/{c.places})
                                </option>
                              ))}
                            </select>
                          ) : (
                            <span className="text-slate-400">{cr ? fmt(cr.startsAt) : "Après validation"}</span>
                          )}
                        </td>
                      ) : null}
                      <td className="px-2 py-2 space-x-2 whitespace-nowrap">
                        <button
                          type="button"
                          className="font-bold text-sky-700"
                          disabled={busy}
                          onClick={() => void act({ action: "family_link_send", inscriptionId: ins.id })}
                        >
                          Renvoyer
                        </button>
                        <button
                          type="button"
                          className="font-bold text-slate-600"
                          disabled={busy}
                          onClick={() =>
                            void act({ action: "family_link_copy", inscriptionId: ins.id }, (d) => {
                              if (typeof d.url === "string") void copy(d.url, "Lien du dossier");
                            })
                          }
                        >
                          Copier
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* ─── Calendrier commun ─── */}
      <section className={card}>
        <div>
          <h2 className="text-sm font-black text-slate-900">Calendrier du parcours</h2>
          <p className="text-xs text-slate-500">
            Les grandes étapes communes à tout le groupe (dossier rectorat, examen, résultats…). Les
            familles voient l’étape en cours dans leur dossier.
          </p>
        </div>
        {etapes.length === 0 ? (
          <p className="text-sm text-slate-500">Aucune étape.</p>
        ) : (
          <ol className="space-y-2">
            {etapes.map((et, i) => {
              const currentIdx = etapes.findIndex((e) => e.id === currentEtapeId);
              const state = currentIdx < 0 ? "a_venir" : i < currentIdx ? "passee" : i === currentIdx ? "en_cours" : "a_venir";
              return (
                <li
                  key={et.id}
                  className={`flex flex-wrap items-start justify-between gap-2 rounded-xl border px-3 py-2 ${
                    state === "en_cours" ? "border-sky-300 bg-sky-50" : "border-slate-200"
                  }`}
                >
                  <div className="min-w-0">
                    <p className="text-sm font-semibold text-slate-900">
                      {state === "passee" ? "✓ " : ""}
                      {et.title}
                      {et.periodLabel ? <span className="font-normal text-slate-500"> · {et.periodLabel}</span> : null}
                      {state === "en_cours" ? (
                        <span className="ml-2 rounded bg-sky-600 px-1.5 py-0.5 text-[10px] font-bold text-white">
                          En cours
                        </span>
                      ) : null}
                    </p>
                    {et.description ? <p className="text-xs text-slate-600">{et.description}</p> : null}
                  </div>
                  <div className="flex flex-wrap gap-2 text-xs">
                    {state !== "en_cours" ? (
                      <button
                        type="button"
                        className="font-bold text-sky-700"
                        disabled={busy}
                        onClick={() => {
                          const notify = window.confirm(
                            `Passer à l’étape « ${et.title} ».\n\nPrévenir aussi les familles des inscrits validés par e-mail ?\n(OK = prévenir, Annuler = sans e-mail)`,
                          );
                          void act({ action: "etape_current", etapeId: et.id, notify });
                        }}
                      >
                        Passer à cette étape
                      </button>
                    ) : null}
                    <button
                      type="button"
                      className="font-bold text-slate-500"
                      disabled={busy || i === 0}
                      aria-label={`Monter l’étape ${et.title}`}
                      onClick={() =>
                        void act({ action: "etape_update", etapeId: et.id, sortOrder: etapes[i - 1].sortOrder - 1 })
                      }
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      className="font-bold text-rose-600"
                      disabled={busy}
                      onClick={() => {
                        if (window.confirm(`Supprimer l’étape « ${et.title} » ?`)) {
                          void act({ action: "etape_delete", etapeId: et.id });
                        }
                      }}
                    >
                      Supprimer
                    </button>
                  </div>
                </li>
              );
            })}
          </ol>
        )}
        <div className="grid gap-2 sm:grid-cols-[2fr_1fr]">
          <label className={label}>
            Nouvelle étape
            <input className={field} value={etTitle} onChange={(e) => setEtTitle(e.target.value)} placeholder="Dossier rectorat" />
          </label>
          <label className={label}>
            Période
            <input className={field} value={etPeriod} onChange={(e) => setEtPeriod(e.target.value)} placeholder="Nov. – déc." />
          </label>
          <label className={`${label} sm:col-span-2`}>
            Explication pour les familles (facultatif)
            <textarea className={field} rows={2} value={etDesc} onChange={(e) => setEtDesc(e.target.value)} />
          </label>
        </div>
        <button
          type="button"
          className="text-xs font-bold text-sky-700"
          disabled={busy || !etTitle.trim()}
          onClick={() =>
            void act({ action: "etape_create", title: etTitle, periodLabel: etPeriod, description: etDesc }, () => {
              setEtTitle("");
              setEtPeriod("");
              setEtDesc("");
            })
          }
        >
          + Ajouter l’étape
        </button>
      </section>

      {/* ─── Créneaux du partenaire ─── */}
      {offre.creneauxEnabled ? (
        <section className={card}>
          <div>
            <h2 className="text-sm font-black text-slate-900">
              {creneauLabel}s · {offre.partnerLabel || "partenaire"}
            </h2>
            <p className="text-xs text-slate-500">
              Le partenaire ajoute ses créneaux depuis son lien. Les familles choisissent jusqu’à{" "}
              {formatDeadline(offre.creneauxChangeDeadlineHours)} avant.{" "}
              {sansCreneau.length === 0
                ? "Tous les élèves validés sont placés."
                : sansCreneau.length === 1
                  ? "1 élève validé encore à placer."
                  : `${sansCreneau.length} élèves validés encore à placer.`}
            </p>
          </div>

          <div className="rounded-xl bg-slate-50 p-3 space-y-2 text-xs">
            <p className="font-semibold text-slate-700">
              Lien du partenaire :{" "}
              {offre.partnerLinkActive ? (
                <span className="text-emerald-700">actif{offre.partnerLinkCreatedAt ? ` depuis le ${fmt(offre.partnerLinkCreatedAt)}` : ""}</span>
              ) : (
                <span className="text-slate-500">aucun</span>
              )}
            </p>
            {partnerUrl ? (
              <p className="break-all rounded-lg bg-white px-2 py-1 font-mono text-[11px] text-slate-700 ring-1 ring-slate-200">
                {partnerUrl}
              </p>
            ) : null}
            <div className="flex flex-wrap gap-3">
              <button
                type="button"
                className="font-bold text-sky-700"
                disabled={busy}
                onClick={() => {
                  if (
                    offre.partnerLinkActive &&
                    !window.confirm("Créer un nouveau lien ? L’ancien lien ne fonctionnera plus.")
                  ) {
                    return;
                  }
                  void act({ action: "partner_link_generate" }, (d) => {
                    if (typeof d.url === "string") {
                      setPartnerUrl(d.url);
                      void copy(d.url, "Lien du partenaire");
                    }
                  });
                }}
              >
                {offre.partnerLinkActive ? "Créer un nouveau lien" : "Créer le lien"}
              </button>
              {offre.partnerLinkActive ? (
                <button
                  type="button"
                  className="font-bold text-rose-600"
                  disabled={busy}
                  onClick={() => {
                    if (window.confirm("Désactiver le lien ? Le partenaire n’aura plus accès.")) {
                      setPartnerUrl(null);
                      void act({ action: "partner_link_revoke" });
                    }
                  }}
                >
                  Désactiver le lien
                </button>
              ) : null}
            </div>
            <p className="text-slate-500">
              Le lien n’est affiché qu’à sa création : copiez-le et envoyez-le au partenaire. Il ne voit que le
              nom et la classe des élèves placés sur ses créneaux.
            </p>
          </div>

          {creneaux.length === 0 ? (
            <p className="text-sm text-slate-500">Aucun créneau pour l’instant.</p>
          ) : (
            <ul className="space-y-2">
              {creneaux.map((c) => {
                const past = Date.parse(c.startsAt) < now;
                return (
                  <li
                    key={c.id}
                    className={`rounded-xl border px-3 py-2 text-sm ${
                      c.status === "annule" ? "border-slate-200 bg-slate-50 text-slate-400" : "border-slate-200"
                    } ${past ? "opacity-70" : ""}`}
                  >
                    <div className="flex flex-wrap items-start justify-between gap-2">
                      <div>
                        <p className="font-semibold">
                          {fmt(c.startsAt)}
                          {c.endsAt ? ` – ${fmtTime(c.endsAt)}` : ""}
                          {c.location ? <span className="font-normal"> · {c.location}</span> : null}
                        </p>
                        <p className="text-xs">
                          {c.status === "annule"
                            ? `Annulé${c.cancelReason ? ` (${c.cancelReason})` : ""}`
                            : `${c.eleves.length}/${c.places} élève(s)`}
                          {c.createdBy === "etablissement" ? " · ajouté par l’établissement" : ""}
                        </p>
                        {c.eleves.length ? (
                          <p className="text-xs text-slate-600">
                            {c.eleves.map((e) => `${e.name}${e.classe ? ` (${e.classe})` : ""}`).join(", ")}
                          </p>
                        ) : null}
                      </div>
                      {c.status === "ouvert" ? (
                        <button
                          type="button"
                          className="text-xs font-bold text-rose-600"
                          disabled={busy}
                          onClick={() => {
                            const reason = window.prompt(
                              `Annuler ce ${creneauLabel.toLowerCase()} ? Les familles des ${c.eleves.length} élève(s) placé(s) seront prévenues.\n\nMotif (facultatif) :`,
                              "",
                            );
                            if (reason !== null) void act({ action: "creneau_cancel", creneauId: c.id, reason });
                          }}
                        >
                          Annuler
                        </button>
                      ) : null}
                    </div>
                  </li>
                );
              })}
            </ul>
          )}

          <div className="grid gap-2 sm:grid-cols-4">
            <label className={label}>
              Début
              <input type="datetime-local" className={field} value={crStart} onChange={(e) => setCrStart(e.target.value)} />
            </label>
            <label className={label}>
              Fin (facultatif)
              <input type="datetime-local" className={field} value={crEnd} onChange={(e) => setCrEnd(e.target.value)} />
            </label>
            <label className={label}>
              Places
              <input type="number" min={1} className={field} value={crPlaces} onChange={(e) => setCrPlaces(e.target.value)} />
            </label>
            <label className={label}>
              Lieu
              <input className={field} value={crLocation} onChange={(e) => setCrLocation(e.target.value)} />
            </label>
          </div>
          <button
            type="button"
            className="text-xs font-bold text-sky-700"
            disabled={busy || !crStart}
            onClick={() =>
              void act(
                {
                  action: "creneau_create",
                  startsAt: new Date(crStart).toISOString(),
                  endsAt: crEnd ? new Date(crEnd).toISOString() : null,
                  places: Math.max(1, Number(crPlaces) || 1),
                  location: crLocation,
                },
                () => {
                  setCrStart("");
                  setCrEnd("");
                },
              )
            }
          >
            + Ajouter un {creneauLabel.toLowerCase()}
          </button>
        </section>
      ) : null}
    </div>
  );
}
