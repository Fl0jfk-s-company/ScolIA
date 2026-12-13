"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { RemplacementDemandeDetail } from "@/app/lib/remplacements-db";
import { blocageDecision } from "@/app/lib/remplacements-rules";
import ActionModal, { type CanauxChoix } from "./ActionModal";
import Planning, { selKey } from "./Planning";
import {
  api,
  btnCls,
  btnDangerCls,
  btnDarkCls,
  cardCls,
  fmtCreneau,
  fmtDate,
  fmtDateTime,
  statutEnvoi,
  STATUT_LABEL,
  TONE_CLS,
  type DestinataireView,
  type MeInfo,
} from "./shared";

type ResultatEnvoi = {
  destinataireId: string;
  displayName: string;
  issue?: "retenu" | "non_retenu" | "annule";
  email: unknown;
  sms: unknown;
  push: unknown;
};

const ISSUE_LABEL: Record<string, { text: string; cls: string }> = {
  retenu: { text: "Retenu(e)", cls: "bg-blue-100 text-blue-800" },
  non_retenu: { text: "Non retenu(e)", cls: "bg-slate-200 text-slate-700" },
  annule: { text: "Annulé", cls: "bg-slate-200 text-slate-700" },
};

type Action = "decider" | "annuler" | "relancer" | null;

const COUVERTURE: Record<string, { text: string; cls: string }> = {
  attribue: { text: "Pourvu", cls: "bg-sky-100 text-sky-800" },
  disponibles: { text: "Des personnes disponibles", cls: "bg-emerald-100 text-emerald-800" },
  aucun: { text: "Personne pour l'instant", cls: "bg-amber-100 text-amber-800" },
};

export default function DemandeDetail({ id, me, onBack }: { id: string; me: MeInfo; onBack: () => void }) {
  const [d, setD] = useState<RemplacementDemandeDetail | null>(null);
  const [error, setError] = useState("");
  const [dests, setDests] = useState<DestinataireView[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [email, setEmail] = useState(true);
  const [sms, setSms] = useState(true);
  const [push, setPush] = useState(true);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const [resultats, setResultats] = useState<ResultatEnvoi[] | null>(null);
  const [resultatsTitre, setResultatsTitre] = useState("");
  const [choix, setChoix] = useState<Set<string>>(new Set());
  const dirty = useRef(false);
  const busyRef = useRef(false);
  const actionRef = useRef<Action>(null);
  const [action, setAction] = useState<Action>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [actionError, setActionError] = useState("");

  const smsDispo = me.smsConfigured && me.reglages.smsActif;

  const load = useCallback(async () => {
    try {
      const j = await api<{ demande: RemplacementDemandeDetail }>(`/api/remplacements/demandes/${encodeURIComponent(id)}`);
      setD(j.demande);
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Erreur.");
    }
  }, [id]);

  useEffect(() => {
    void load();
    api<{ destinataires: DestinataireView[] }>("/api/remplacements/destinataires")
      .then((j) => setDests(j.destinataires.filter((x) => x.actif)))
      .catch(() => setDests([]));
  }, [load]);

  // Rafraîchissement toutes les 15 s, seulement si l'onglet est visible.
  useEffect(() => {
    const t = setInterval(() => {
      if (document.visibilityState === "visible") void load();
    }, 15000);
    return () => clearInterval(t);
  }, [load]);

  // Pré-remplit la sélection avec les attributions existantes, tant que l'utilisateur n'a rien touché.
  useEffect(() => {
    actionRef.current = action;
  }, [action]);

  useEffect(() => {
    // Pas de rechargement de la sélection pendant qu'une fenêtre d'action est ouverte (le récapitulatif doit rester stable).
    if (!d || dirty.current || actionRef.current !== null) return;
    const n = new Set<string>();
    for (const c of d.creneaux) for (const did of c.attribues) n.add(selKey(c.id, did));
    setChoix(n);
  }, [d]);

  const invByDest = useMemo(() => new Map((d?.invitations ?? []).map((i) => [i.destinataire.id, i])), [d]);

  function toggle(did: string) {
    setSelected((s) => {
      const n = new Set(s);
      if (n.has(did)) n.delete(did);
      else n.add(did);
      return n;
    });
  }

  function toggleChoix(creneauId: string, did: string) {
    dirty.current = true;
    setChoix((s) => {
      const n = new Set(s);
      const k = selKey(creneauId, did);
      if (n.has(k)) n.delete(k);
      else n.add(k);
      return n;
    });
  }

  function ouvrirAction(a: Action) {
    setActionError("");
    setAction(a);
  }

  async function lancerAction(a: Exclude<Action, null>, canaux: CanauxChoix, prevenirNonRetenus: boolean) {
    if (actionBusy || busyRef.current) return;
    busyRef.current = true;
    setActionBusy(true);
    setActionError("");
    try {
      const base = `/api/remplacements/demandes/${encodeURIComponent(id)}/${a}`;
      const body =
        a === "decider"
          ? {
              attributions: [...choix].map((k) => {
                const [creneauId, destinataireId] = k.split("|");
                return { creneauId, destinataireId };
              }),
              canaux,
              prevenirNonRetenus,
            }
          : { canaux };
      const j = await api<{ resultats: ResultatEnvoi[] }>(base, { method: "POST", body: JSON.stringify(body) });
      setResultats(j.resultats);
      setResultatsTitre(a === "decider" ? "Décision enregistrée : résultat des envois" : a === "annuler" ? "Demande annulée : résultat des envois" : "Relance : résultat des envois");
      setAction(null);
      dirty.current = false;
      await load();
    } catch (e) {
      setActionError(e instanceof Error ? e.message : "Erreur.");
    } finally {
      busyRef.current = false;
      setActionBusy(false);
    }
  }

  async function envoyer() {
    if (busy || busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setError("");
    try {
      const j = await api<{ resultats: ResultatEnvoi[] }>(`/api/remplacements/demandes/${encodeURIComponent(id)}/envoyer`, {
        method: "POST",
        body: JSON.stringify({ destinataireIds: [...selected], canaux: { email, sms: sms && smsDispo, push } }),
      });
      setResultats(j.resultats);
      setResultatsTitre("Résultat de l'envoi");
      setConfirm(false);
      setSelected(new Set());
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : "Erreur.");
      setConfirm(false);
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  if (!d) {
    return (
      <div className="space-y-3">
        <button type="button" className={btnCls} onClick={onBack}>
          ← Retour
        </button>
        {error ? <p className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-800">{error}</p> : <p className="text-sm text-slate-500">Chargement…</p>}
      </div>
    );
  }

  const st = STATUT_LABEL[d.statut];
  const peutEnvoyer = d.statut === "ouverte";
  // L'heure limite ne bloque que les réponses : on peut décider jusqu'à la fin du jour de la demande.
  const peutDecider = blocageDecision({ statut: d.statut === "expiree" ? "ouverte" : d.statut, date: d.date }) === null;
  const partielle = d.statut === "ouverte" && d.decidedAt !== null;
  const nbPourvus = d.creneaux.filter((c) => c.attribues.length > 0).length;
  // Même règle que le serveur : envoyée, sans réponse, ni refus, personne active, pas encore retenue.
  const aRelancer = d.invitations.filter((i) => i.sentAt && !i.respondedAt && !i.refusTotal && i.destinataire.actif && !i.issue);
  const aRenvoyerAnnulation = d.statut === "annulee" ? d.invitations.filter((i) => i.issue === "annule" && i.sentAt && !i.notifiedAt) : [];
  const nomDe = new Map(d.invitations.map((i) => [i.destinataire.id, i.destinataire.displayName]));
  const choixParCreneau = d.creneaux.map((c) => ({
    c,
    ids: [...choix].filter((k) => k.startsWith(`${c.id}|`)).map((k) => k.split("|")[1]),
  }));
  const sansReponse = [...choix].filter((k) => {
    const [cid, did] = k.split("|");
    return invByDest.get(did)?.reponses[cid] !== true;
  });
  const aucunCanal = !email && !(sms && smsDispo) && !push;

  return (
    <div className="space-y-4">
      <button type="button" className={btnCls} onClick={onBack}>
        ← Retour à la liste
      </button>

      <div className={cardCls}>
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-lg font-bold capitalize text-slate-900">{fmtDate(d.date)}</h2>
          <span className={`rounded-full px-2 py-0.5 text-xs font-bold ${st.cls}`}>{st.text}</span>
        </div>
        {d.remplaceLabel && <p className="mt-1 text-sm text-slate-700">Remplace : {d.remplaceLabel}</p>}
        {d.note && <p className="mt-1 whitespace-pre-line text-sm text-slate-600">{d.note}</p>}
        {d.deadline && <p className="mt-1 text-xs font-semibold text-slate-500">Réponse avant le {fmtDateTime(d.deadline)}</p>}
        <ul className="mt-3 space-y-2">
          {d.creneaux.map((c) => {
            const cv = COUVERTURE[c.couverture] ?? COUVERTURE.aucun;
            return (
              <li key={c.id} className="flex flex-wrap items-center gap-2 rounded-xl bg-slate-50 px-3 py-2">
                <span className="font-bold text-slate-900">{fmtCreneau(c)}</span>
                <span className="text-sm text-slate-600">{[c.mission, c.lieu].filter(Boolean).join(" · ")}</span>
                <span className={`ml-auto rounded-full px-2 py-0.5 text-xs font-bold ${cv.cls}`}>
                  {cv.text}
                  {c.couverture === "disponibles" ? ` (${c.disponibles.length})` : ""}
                </span>
              </li>
            );
          })}
        </ul>
      </div>

      {/* Planning + décision */}
      <div className={`${cardCls} space-y-3`}>
        <h3 className="text-base font-bold text-slate-900">Planning des réponses</h3>
        <Planning creneaux={d.creneaux} invitations={d.invitations} selected={choix} editable={peutDecider} onToggle={toggleChoix} />
        <ul className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-slate-600">
          <li><span className="mr-1 inline-block h-3 w-3 rounded bg-emerald-100 ring-1 ring-emerald-400" />Disponible</li>
          <li><span className="mr-1 inline-block h-3 w-3 rounded bg-rose-50 ring-1 ring-rose-200" />Indisponible</li>
          <li><span className="mr-1 inline-block h-3 w-3 rounded border border-dashed border-slate-400 bg-white" />Pas de réponse</li>
          <li><span className="mr-1 inline-block h-3 w-3 rounded bg-blue-600" />Retenu</li>
        </ul>
        {peutDecider ? (
          <div className="flex flex-wrap items-center gap-2">
            <p className="text-sm text-slate-600">
              {d.statut === "pourvue"
                ? "Vous pouvez changer la décision : cliquez sur les blocs."
                : partielle
                  ? `Décision partielle : ${nbPourvus} créneau${nbPourvus > 1 ? "x" : ""} sur ${d.creneaux.length} pourvu${nbPourvus > 1 ? "s" : ""}. La demande reste ouverte.`
                  : "Cliquez sur un bloc pour choisir la personne (plusieurs possibles par créneau)."}
            </p>
            <button type="button" className={`${btnDarkCls} ml-auto`} disabled={choix.size === 0 || actionBusy} onClick={() => ouvrirAction("decider")}>
              Valider la décision
            </button>
          </div>
        ) : (
          <p className="text-sm text-slate-500">Cette demande n&apos;accepte plus de décision.</p>
        )}
      </div>

      {d.statut === "ouverte" && aRelancer.length > 0 && (
        <div>
          <button type="button" className={btnCls} disabled={actionBusy} onClick={() => ouvrirAction("relancer")}>
            Relancer ceux qui n&apos;ont pas répondu ({aRelancer.length})
          </button>
        </div>
      )}

      {aRenvoyerAnnulation.length > 0 && (
        <div>
          <button type="button" className={btnCls} disabled={actionBusy} onClick={() => ouvrirAction("annuler")}>
            Renvoyer l&apos;annulation ({aRenvoyerAnnulation.length})
          </button>
        </div>
      )}

      {resultats && (
        <div className={`${cardCls} space-y-2`}>
          <div className="flex items-center justify-between gap-2">
            <h4 className="text-sm font-bold text-slate-900">{resultatsTitre}</h4>
            <button type="button" className="text-xs font-bold underline" onClick={() => setResultats(null)}>
              Fermer
            </button>
          </div>
          {resultats.length === 0 && <p className="text-sm text-slate-500">Personne à prévenir.</p>}
          {resultats.map((r) => (
            <ResultatLigne key={r.destinataireId} r={r} />
          ))}
        </div>
      )}

      {error && <p className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-800">{error}</p>}

      {/* Suivi des invités */}
      <div className={cardCls}>
        <h3 className="mb-2 text-base font-bold text-slate-900">Suivi des réponses</h3>
        {d.invitations.length === 0 ? (
          <p className="text-sm text-slate-500">Personne n&apos;a encore été prévenu.</p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead className="text-xs uppercase text-slate-500">
                <tr>
                  <th className="py-1 pr-3">Personne</th>
                  <th className="py-1 pr-3">Envoyé</th>
                  <th className="py-1 pr-3">Ouvert</th>
                  <th className="py-1 pr-3">Réponse</th>
                  <th className="py-1 pr-3">Issue</th>
                </tr>
              </thead>
              <tbody>
                {d.invitations.map((i) => (
                  <tr key={i.id} className="border-t border-slate-100 align-top">
                    <td className="py-2 pr-3 font-semibold text-slate-900">{i.destinataire.displayName}</td>
                    <td className="py-2 pr-3 text-slate-600">{i.sentAt ? fmtDateTime(i.sentAt) : "—"}</td>
                    <td className="py-2 pr-3 text-slate-600">{i.openedAt ? fmtDateTime(i.openedAt) : "non"}</td>
                    <td className="py-2 pr-3">
                      {i.refusTotal ? (
                        <span className="font-semibold text-rose-700">Ne peut pas</span>
                      ) : i.respondedAt ? (
                        <div className="space-y-0.5">
                          {d.creneaux.map((c) => (
                            <div key={c.id} className="text-xs">
                              {fmtCreneau(c)} :{" "}
                              {i.reponses[c.id] === true ? (
                                <span className="font-bold text-emerald-700">oui</span>
                              ) : i.reponses[c.id] === false ? (
                                <span className="font-bold text-rose-700">non</span>
                              ) : (
                                <span className="text-slate-400">—</span>
                              )}
                            </div>
                          ))}
                        </div>
                      ) : (
                        <span className="text-slate-400">pas de réponse</span>
                      )}
                    </td>
                    <td className="py-2 pr-3">
                      {i.issue ? (
                        <div className="space-y-0.5">
                          <span className={`rounded-full px-2 py-0.5 text-xs font-bold ${ISSUE_LABEL[i.issue].cls}`}>{ISSUE_LABEL[i.issue].text}</span>
                          <div className="text-xs text-slate-500">{i.notifiedAt ? `prévenu(e) le ${fmtDateTime(i.notifiedAt)}` : "pas encore prévenu(e)"}</div>
                        </div>
                      ) : (
                        <span className="text-slate-400">—</span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>

      {/* Prévenir */}
      {peutEnvoyer && (
        <div className={`${cardCls} space-y-3`}>
          <h3 className="text-base font-bold text-slate-900">Prévenir des surveillants</h3>
          {dests.length === 0 ? (
            <p className="text-sm text-slate-500">
              Aucun destinataire actif. Ajoutez-en dans l&apos;onglet « Réglages ».
            </p>
          ) : (
            <>
              <button
                type="button"
                className="text-sm font-bold underline"
                onClick={() => setSelected(selected.size === dests.length ? new Set() : new Set(dests.map((x) => x.id)))}
              >
                {selected.size === dests.length ? "Tout décocher" : "Tout cocher"}
              </button>
              <ul className="space-y-1">
                {dests.map((x) => {
                  const inv = invByDest.get(x.id);
                  return (
                    <li key={x.id}>
                      <label className="flex min-h-11 cursor-pointer items-center gap-3 rounded-xl px-2 py-1.5 hover:bg-slate-50">
                        <input type="checkbox" className="h-5 w-5" checked={selected.has(x.id)} onChange={() => toggle(x.id)} />
                        <span className="text-base font-semibold text-slate-900">{x.displayName}</span>
                        {!x.phoneMobile && <span className="text-xs font-semibold text-amber-700">pas de portable</span>}
                        {inv?.sentAt && <span className="text-xs text-slate-500">déjà prévenu(e)</span>}
                      </label>
                    </li>
                  );
                })}
              </ul>

              <div className="flex flex-wrap gap-4 border-t border-slate-100 pt-3">
                <label className="flex items-center gap-2 text-base font-semibold">
                  <input type="checkbox" className="h-5 w-5" checked={email} onChange={(e) => setEmail(e.target.checked)} /> E-mail
                </label>
                <label className={`flex items-center gap-2 text-base font-semibold ${smsDispo ? "" : "text-slate-400"}`}>
                  <input type="checkbox" className="h-5 w-5" disabled={!smsDispo} checked={sms && smsDispo} onChange={(e) => setSms(e.target.checked)} /> SMS
                  {!smsDispo && <span className="text-xs font-normal">non configuré</span>}
                </label>
                <label className="flex items-center gap-2 text-base font-semibold">
                  <input type="checkbox" className="h-5 w-5" checked={push} onChange={(e) => setPush(e.target.checked)} /> Notification
                </label>
              </div>
              {smsDispo && me.reglages.smsModeEssai && (
                <p className="rounded-xl bg-amber-50 px-3 py-2 text-sm font-semibold text-amber-900">Mode essai : aucun SMS réel ne sera envoyé.</p>
              )}

              <div className="rounded-xl bg-slate-50 px-3 py-2 text-sm text-slate-600">
                <span className="font-semibold">Aperçu :</span> « Remplacement {fmtDate(d.date)}{" "}
                {d.creneaux.map((c) => fmtCreneau(c)).join(" et ")}. Disponible ? Répondez avec votre lien personnel. »
                <div className="mt-1 text-xs text-slate-500">Le nom de la personne remplacée n&apos;est pas dans le SMS.</div>
              </div>

              {!confirm ? (
                <button type="button" className={`${btnDarkCls} w-full sm:w-auto`} disabled={selected.size === 0 || aucunCanal} onClick={() => setConfirm(true)}>
                  Envoyer à {selected.size} personne{selected.size > 1 ? "s" : ""}
                </button>
              ) : (
                <div className="space-y-2 rounded-xl bg-amber-50 p-3 ring-1 ring-amber-200">
                  <p className="text-sm font-bold text-amber-900">
                    Confirmer l&apos;envoi à {selected.size} personne{selected.size > 1 ? "s" : ""} ?
                  </p>
                  <div className="flex gap-2">
                    <button type="button" className={btnDarkCls} disabled={busy} onClick={envoyer}>
                      {busy ? "Envoi…" : "Oui, envoyer"}
                    </button>
                    <button type="button" className={btnCls} disabled={busy} onClick={() => setConfirm(false)}>
                      Annuler
                    </button>
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      )}

      {d.statut !== "annulee" && (
        <div className="pt-2">
          <button type="button" className={btnDangerCls} disabled={actionBusy} onClick={() => ouvrirAction("annuler")}>
            Annuler la demande
          </button>
        </div>
      )}

      {action === "decider" && (
        <ActionModal
          title="Valider la décision"
          confirmLabel="Valider et prévenir"
          busyLabel="Envoi…"
          prevenir
          smsDispo={smsDispo}
          smsEssai={me.reglages.smsModeEssai}
          busy={actionBusy}
          error={actionError}
          onClose={() => setAction(null)}
          onConfirm={(canaux, prev) => void lancerAction("decider", canaux, prev)}
        >
          <ul className="space-y-1">
            {choixParCreneau.map(({ c, ids }) => (
              <li key={c.id} className="rounded-xl bg-slate-50 px-3 py-2">
                <span className="font-bold text-slate-900">{fmtCreneau(c)}</span>
                {c.mission || c.lieu ? <span className="text-slate-600"> · {[c.mission, c.lieu].filter(Boolean).join(" · ")}</span> : null}
                <div className={ids.length ? "font-semibold text-blue-800" : "font-semibold text-amber-800"}>
                  {ids.length ? ids.map((x) => nomDe.get(x) ?? "?").join(", ") : "personne (créneau non pourvu)"}
                </div>
              </li>
            ))}
          </ul>
          {sansReponse.length > 0 && (
            <p className="mt-2 rounded-xl bg-amber-50 px-3 py-2 font-semibold text-amber-900">
              Attention : {sansReponse.length} choix concerne{sansReponse.length > 1 ? "nt" : ""} quelqu&apos;un qui n&apos;a pas répondu « oui » à ce créneau.
            </p>
          )}
        </ActionModal>
      )}

      {action === "annuler" && (
        <ActionModal
          title={d.statut === "annulee" ? "Renvoyer l'annulation" : "Annuler la demande ?"}
          confirmLabel={d.statut === "annulee" ? `Renvoyer à ${aRenvoyerAnnulation.length} personne${aRenvoyerAnnulation.length > 1 ? "s" : ""}` : "Oui, annuler la demande"}
          busyLabel={d.statut === "annulee" ? "Envoi…" : "Annulation…"}
          danger
          smsDispo={smsDispo}
          smsEssai={me.reglages.smsModeEssai}
          busy={actionBusy}
          error={actionError}
          onClose={() => setAction(null)}
          onConfirm={(canaux, prev) => void lancerAction("annuler", canaux, prev)}
        >
          {d.statut === "annulee" ? (
            <>
              <p className="mb-1">La demande est déjà annulée. Ces personnes n&apos;ont pas encore reçu le message d&apos;annulation :</p>
              <ul className="list-disc pl-5 font-semibold text-slate-900">
                {aRenvoyerAnnulation.map((i) => (
                  <li key={i.id}>{i.destinataire.displayName}</li>
                ))}
              </ul>
            </>
          ) : (
            <p>Les personnes déjà prévenues recevront un message d&apos;annulation. Cette action ne peut pas être défaite.</p>
          )}
        </ActionModal>
      )}

      {action === "relancer" && (
        <ActionModal
          title="Relancer"
          confirmLabel={`Relancer ${aRelancer.length} personne${aRelancer.length > 1 ? "s" : ""}`}
          busyLabel="Envoi…"
          smsDispo={smsDispo}
          smsEssai={me.reglages.smsModeEssai}
          busy={actionBusy}
          error={actionError}
          onClose={() => setAction(null)}
          onConfirm={(canaux, prev) => void lancerAction("relancer", canaux, prev)}
        >
          <p className="mb-1">Ces personnes n&apos;ont pas encore répondu :</p>
          <ul className="list-disc pl-5 font-semibold text-slate-900">
            {aRelancer.map((i) => (
              <li key={i.id}>{i.destinataire.displayName}</li>
            ))}
          </ul>
        </ActionModal>
      )}
    </div>
  );
}

function ResultatLigne({ r }: { r: ResultatEnvoi }) {
  const iss = r.issue ? ISSUE_LABEL[r.issue] : null;
  return (
    <div className="rounded-xl bg-slate-50 px-3 py-2 text-sm">
      <div className="flex flex-wrap items-center gap-2 font-semibold text-slate-900">
        {r.displayName}
        {iss && <span className={`rounded-full px-2 py-0.5 text-xs font-bold ${iss.cls}`}>{iss.text}</span>}
      </div>
      {(
        [
          ["E-mail", r.email, "email"],
          ["SMS", r.sms, "sms"],
          ["Notification", r.push, "push"],
        ] as const
      ).map(([lbl, v, canal]) => {
        const s = statutEnvoi(v, canal);
        return (
          <div key={lbl} className={TONE_CLS[s.tone]}>
            {lbl} : {s.text}
          </div>
        );
      })}
    </div>
  );
}
