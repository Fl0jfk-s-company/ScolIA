"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import ModuleTabNav from "@/app/components/module-chrome/ModuleTabNav";
import { exportQrSheetsPdf } from "@/app/lib/spe-choix-qr-pdf";
import { exportClassePdf, exportProfPlanningPdf, listProfs } from "@/app/lib/spe-choix-prof-pdf";
import { parseHoraire } from "@/app/lib/spe-choix-rules";
import type { SpeCampagneRecord, SpeCreneauView, SpeOverview } from "@/app/lib/spe-choix-db";

const TZ = "Europe/Paris";
const hm = (iso: string) =>
  new Date(iso).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: TZ }).replace(":", "h");
const dayFr = (iso: string) =>
  new Date(iso).toLocaleDateString("fr-FR", { weekday: "short", day: "numeric", month: "short", timeZone: TZ });
const byClasse = (a: string, b: string) => a.localeCompare(b, "fr", { numeric: true });

async function api<T = unknown>(url: string, init?: RequestInit): Promise<T> {
  const r = await fetch(url, { cache: "no-store", ...init, headers: { "Content-Type": "application/json", ...(init?.headers || {}) } });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.error || "Erreur.");
  return j as T;
}

const btn =
  "rounded-lg px-3 py-1.5 text-xs font-bold ring-1 ring-slate-300 text-slate-700 hover:bg-slate-50 disabled:opacity-40 disabled:cursor-not-allowed";
const btnDark = "rounded-lg px-3 py-1.5 text-xs font-bold bg-slate-900 text-white hover:bg-slate-800 disabled:opacity-40 disabled:cursor-not-allowed";
const btnDanger = "rounded-lg px-3 py-1.5 text-xs font-bold text-rose-700 ring-1 ring-rose-200 hover:bg-rose-50 disabled:opacity-40";
const input = "rounded-lg border border-slate-300 px-2 py-1.5 text-sm bg-white";
const card = "rounded-2xl bg-white p-4 ring-1 ring-slate-200";

function toLocalInput(iso: string | null): string {
  if (!iso) return "";
  const d = new Date(iso);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

const STATUS_LABEL: Record<SpeCampagneRecord["status"], { text: string; cls: string }> = {
  brouillon: { text: "Brouillon", cls: "bg-slate-100 text-slate-700" },
  ouverte: { text: "Ouverte aux élèves", cls: "bg-emerald-100 text-emerald-800" },
  close: { text: "Fermée", cls: "bg-amber-100 text-amber-800" },
};

type Section = "eleves" | "creneaux" | "reglages" | "exports";

function Stat({ label, value, tone }: { label: string; value: string; tone?: "ok" | "warn" }) {
  return (
    <div className="rounded-xl bg-slate-50 px-3 py-2">
      <div className="text-[11px] font-semibold uppercase tracking-wide text-slate-500">{label}</div>
      <div className={`text-lg font-bold ${tone === "ok" ? "text-emerald-700" : tone === "warn" ? "text-amber-700" : "text-slate-900"}`}>{value}</div>
    </div>
  );
}

export default function SpeChoixStaffTab() {
  const [campagnes, setCampagnes] = useState<SpeCampagneRecord[]>([]);
  const [classes, setClasses] = useState<string[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [ov, setOv] = useState<SpeOverview | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [section, setSection] = useState<Section>("eleves");
  const [loaded, setLoaded] = useState(false);

  const flash = (text: string, ok = true) => setMsg({ ok, text });

  const loadList = useCallback(async () => {
    const j = await api<{ campagnes: SpeCampagneRecord[]; classes: string[] }>("/api/spe-choix");
    setCampagnes(j.campagnes);
    setClasses(j.classes);
    return j.campagnes;
  }, []);

  const loadOv = useCallback(async (id: string) => {
    setOv(await api<SpeOverview>(`/api/spe-choix/${id}`));
  }, []);

  useEffect(() => {
    loadList()
      .then((l) => setSelectedId((cur) => cur ?? l[0]?.id ?? null))
      .catch((e) => flash(e.message, false))
      .finally(() => setLoaded(true));
  }, [loadList]);

  useEffect(() => {
    if (selectedId) loadOv(selectedId).catch((e) => flash(e.message, false));
    else setOv(null);
  }, [selectedId, loadOv]);

  async function run(fn: () => Promise<void>, okText?: string) {
    setBusy(true);
    setMsg(null);
    try {
      await fn();
      if (okText) flash(okText);
    } catch (e) {
      flash(e instanceof Error ? e.message : "Erreur.", false);
    } finally {
      setBusy(false);
    }
  }

  const c = ov?.campagne;

  async function patchCampagne(patch: Record<string, unknown>, okText?: string) {
    if (!selectedId) return;
    await run(async () => {
      await api(`/api/spe-choix/${selectedId}`, { method: "PATCH", body: JSON.stringify(patch) });
      await Promise.all([loadList(), loadOv(selectedId)]);
    }, okText);
  }

  /* ─── Nouvelle campagne ─── */
  const [creating, setCreating] = useState(false);
  const [nTitle, setNTitle] = useState("");
  const [nClasses, setNClasses] = useState<string[]>([]);
  const [nMin, setNMin] = useState(4);
  const [nMax, setNMax] = useState(4);
  const [nDeadline, setNDeadline] = useState("");
  const [nEventDate, setNEventDate] = useState("");

  async function createCampagne() {
    await run(async () => {
      const j = await api<{ campagne: SpeCampagneRecord }>("/api/spe-choix", {
        method: "POST",
        body: JSON.stringify({
          title: nTitle,
          classes: nClasses,
          minChoix: nMin,
          maxChoix: nMax,
          deadline: nDeadline ? new Date(nDeadline).toISOString() : null,
          eventDate: nEventDate || null,
        }),
      });
      await loadList();
      setSelectedId(j.campagne.id);
      setCreating(false);
      setNTitle("");
      setSection("creneaux");
    }, "Campagne créée (en brouillon). Ajoutez maintenant les créneaux.");
  }

  /* ─── Créneaux ─── */
  const [cSpe, setCSpe] = useState("");
  const [cProf, setCProf] = useState("");
  const [cStart, setCStart] = useState("");
  const [cEnd, setCEnd] = useState("");
  const [cPlaces, setCPlaces] = useState(8);
  const [openCreneau, setOpenCreneau] = useState<string | null>(null);

  async function addCreneau() {
    if (!selectedId) return;
    await run(async () => {
      await api(`/api/spe-choix/${selectedId}/creneaux`, {
        method: "POST",
        body: JSON.stringify({
          creneaux: [{ spe: cSpe, prof: cProf, startsAt: new Date(cStart).toISOString(), endsAt: new Date(cEnd).toISOString(), places: cPlaces }],
        }),
      });
      await loadOv(selectedId);
      setCSpe("");
    }, "Créneau ajouté.");
  }

  async function removeCreneau(x: SpeCreneauView) {
    if (!selectedId) return;
    const force = x.inscrits > 0;
    if (force && !window.confirm(`${x.inscrits} élève(s) inscrits sur ce créneau seront retirés (et leur validation levée). Continuer ?`)) return;
    await run(async () => {
      await api(`/api/spe-choix/${selectedId}/creneaux/${x.id}${force ? "?force=1" : ""}`, { method: "DELETE" });
      await loadOv(selectedId);
    }, "Créneau supprimé.");
  }

  async function editPlaces(x: SpeCreneauView) {
    const v = window.prompt("Nombre de places maximum :", String(x.places));
    if (!v || !selectedId) return;
    await run(async () => {
      await api(`/api/spe-choix/${selectedId}/creneaux/${x.id}`, { method: "PATCH", body: JSON.stringify({ places: Number(v) }) });
      await loadOv(selectedId);
    });
  }

  /* ─── Import Excel ─── */
  const [imp, setImp] = useState<{ rows: Array<{ prof: string; spe: string; horaire: string }>; ignorees: number } | null>(null);
  const [impDate, setImpDate] = useState("");
  const [impDuree, setImpDuree] = useState(30);
  const [impSpeciales, setImpSpeciales] = useState("STSS=60");
  const [impPlaces, setImpPlaces] = useState(8);
  const [impApercu, setImpApercu] = useState<{ nb: number; erreurs: string[] } | null>(null);

  useEffect(() => {
    setImpDate((cur) => cur || ov?.campagne.eventDate || "");
  }, [ov?.campagne.eventDate]);

  async function readExcel(file: File) {
    await run(async () => {
      const XLSX = await import("xlsx");
      const wb = XLSX.read(await file.arrayBuffer(), { type: "array" });
      const raw = XLSX.utils.sheet_to_json<unknown[]>(wb.Sheets[wb.SheetNames[0]], { header: 1, blankrows: false });
      const rows: Array<{ prof: string; spe: string; horaire: string }> = [];
      let ignorees = 0;
      for (const line of raw) {
        const cells = line.map((x) => String(x ?? "").trim());
        const last = cells[cells.length - 1] || "";
        if (!parseHoraire(last)) {
          if (cells.some(Boolean)) ignorees++;
          continue;
        }
        if (cells.length >= 4) rows.push({ prof: `${cells[1]} ${cells[0]}`.trim(), spe: cells[2], horaire: last });
        else rows.push({ prof: cells[0], spe: cells[1], horaire: last });
      }
      setImp({ rows, ignorees: Math.max(0, ignorees - 1) });
      setImpApercu(null);
    });
  }

  function importBody(apercu: boolean) {
    const speciales: Record<string, number> = {};
    for (const part of impSpeciales.split(/[;,\n]/)) {
      const [k, v] = part.split("=").map((s) => s.trim());
      if (k && Number(v) >= 5) speciales[k] = Number(v);
    }
    return JSON.stringify({
      import: {
        rows: imp!.rows,
        date: impDate,
        dureeMin: impDuree,
        dureeParSpe: speciales,
        places: impPlaces,
        // getTimezoneOffset : -60 à Paris en hiver (heure locale → UTC).
        utcOffsetMinutes: new Date(`${impDate}T12:00:00`).getTimezoneOffset(),
        apercu,
      },
    });
  }

  async function previewImport() {
    if (!selectedId || !imp || !impDate) return;
    await run(async () => {
      setImpApercu(await api(`/api/spe-choix/${selectedId}/creneaux`, { method: "POST", body: importBody(true) }));
    });
  }

  async function doImport() {
    if (!selectedId || !imp || !impDate) return;
    await run(async () => {
      const j = await api<{ ajoutes: number }>(`/api/spe-choix/${selectedId}/creneaux`, { method: "POST", body: importBody(false) });
      await loadOv(selectedId);
      setImp(null);
      setImpApercu(null);
      flash(`${j.ajoutes} créneaux créés.`);
    });
  }

  /* ─── QR ─── */
  async function generateQr(opts: { onlyMissing: boolean; classe?: string; eleveId?: string }, confirmText?: string) {
    if (!selectedId || !c) return;
    if (confirmText && !window.confirm(confirmText)) return;
    await run(async () => {
      const j = await api<{ liens: Array<{ nom: string; prenom: string; classe: string; url: string }> }>(`/api/spe-choix/${selectedId}/qr`, {
        method: "POST",
        body: JSON.stringify({
          onlyMissing: opts.onlyMissing,
          classes: opts.classe ? [opts.classe] : undefined,
          eleveIds: opts.eleveId ? [opts.eleveId] : undefined,
        }),
      });
      if (j.liens.length === 0) {
        flash("Aucun nouveau QR à générer : tous les élèves ciblés en ont déjà un.");
        return;
      }
      await exportQrSheetsPdf(c.title, j.liens);
      await loadOv(selectedId);
      const attention = c.status === "brouillon" ? " Attention : ouvrez la campagne aux élèves avant de les distribuer." : "";
      flash(`${j.liens.length} QR généré${j.liens.length > 1 ? "s" : ""} (PDF téléchargé).${attention}`);
    });
  }

  /**
   * Relance : PDF des élèves non validés (aucun choix / en cours), classe par classe, avec un QR neuf
   * pour chacun (les liens ne sont jamais conservés : on ne peut pas réimprimer l'ancien QR).
   * Les choix déjà faits sont conservés.
   */
  async function relanceNonValides(classe?: string) {
    if (!selectedId || !c || !ov) return;
    const cibles = ov.eleves.filter((e) => !e.valide && (!classe || (e.classe || "Sans classe") === classe));
    if (cibles.length === 0) {
      flash("Tous les élèves ont validé leurs choix.");
      return;
    }
    const n = cibles.length;
    if (
      !window.confirm(
        `${n} élève${n > 1 ? "s n'ont" : " n'a"} pas validé${classe ? ` en ${classe}` : ""}. Un nouveau QR sera imprimé pour ${n > 1 ? "chacun" : "lui"} : ` +
          `l'ancien QR de ${n > 1 ? "ces élèves" : "cet élève"} cessera de fonctionner (les choix déjà faits sont gardés). Continuer ?`,
      )
    )
      return;
    await run(async () => {
      const j = await api<{ liens: Array<{ eleveId: string; nom: string; prenom: string; classe: string; url: string }> }>(`/api/spe-choix/${selectedId}/qr`, {
        method: "POST",
        body: JSON.stringify({ onlyMissing: false, eleveIds: cibles.map((e) => e.id) }),
      });
      const byId = new Map(cibles.map((e) => [e.id, e]));
      const cards = j.liens.map((l) => {
        const e = byId.get(l.eleveId);
        const nb = e?.nbChoix ?? 0;
        const choix = choixParEleve.get(l.eleveId) ?? [];
        return {
          ...l,
          statut: {
            aucun: nb === 0,
            label: nb === 0 ? "Aucun choix" : `En cours (${nb}/${c.maxChoix}) — pas validé`,
            detail: choix.length ? choix.map((x) => `${x.spe} ${hm(x.startsAt)}`).join(", ") : undefined,
          },
        };
      });
      await exportQrSheetsPdf(c.title, cards, { relance: true });
      await loadOv(selectedId);
      const attention = c.status !== "ouverte" ? " Attention : la campagne n'est pas ouverte, les élèves ne pourront pas choisir." : "";
      flash(`PDF de relance téléchargé (${cards.length} élève${cards.length > 1 ? "s" : ""}).${attention}`);
    });
  }

  /* ─── Export Excel ─── */
  async function exportXlsx() {
    if (!ov) return;
    const XLSX = await import("xlsx");
    const byId = new Map(ov.creneaux.map((x) => [x.id, x]));
    const lignes: Array<Record<string, string>> = [];
    for (const [cid, list] of Object.entries(ov.inscritsParCreneau)) {
      const cr = byId.get(cid);
      if (!cr) continue;
      for (const e of list) {
        lignes.push({
          Spécialité: cr.spe,
          Professeur: cr.prof,
          Jour: dayFr(cr.startsAt),
          Horaire: `${hm(cr.startsAt)}-${hm(cr.endsAt)}`,
          Classe: e.classe,
          Nom: e.nom,
          Prénom: e.prenom,
        });
      }
    }
    lignes.sort((a, b) => a["Spécialité"].localeCompare(b["Spécialité"]) || a.Horaire.localeCompare(b.Horaire) || a.Nom.localeCompare(b.Nom));
    const suivi = ov.eleves.map((e) => ({ Classe: e.classe, Nom: e.nom, Prénom: e.prenom, "Nb choix": e.nbChoix, Validé: e.valide ? "oui" : "non" }));
    const wb = XLSX.utils.book_new();
    XLSX.utils.book_append_sheet(wb, XLSX.utils.json_to_sheet(lignes), "Inscrits par créneau");
    XLSX.utils.book_append_sheet(wb, XLSX.utils.json_to_sheet(suivi), "Suivi élèves");
    XLSX.writeFile(wb, "choix-specialites.xlsx");
  }

  /* ─── Données dérivées ─── */
  const choixParEleve = useMemo(() => {
    const m = new Map<string, SpeCreneauView[]>();
    if (!ov) return m;
    const byId = new Map(ov.creneaux.map((x) => [x.id, x]));
    for (const [cid, list] of Object.entries(ov.inscritsParCreneau)) {
      const cr = byId.get(cid);
      if (!cr) continue;
      for (const e of list) (m.get(e.eleveId) ?? m.set(e.eleveId, []).get(e.eleveId)!).push(cr);
    }
    for (const l of m.values()) l.sort((a, b) => a.startsAt.localeCompare(b.startsAt));
    return m;
  }, [ov]);

  const stats = useMemo(() => {
    if (!ov) return null;
    const total = ov.eleves.length;
    const valides = ov.eleves.filter((e) => e.valide).length;
    const sansChoix = ov.eleves.filter((e) => e.nbChoix === 0).length;
    const sansQr = ov.eleves.filter((e) => !e.qrEmis).length;
    const places = ov.creneaux.reduce((n, x) => n + x.places, 0);
    const pris = ov.creneaux.reduce((n, x) => n + x.inscrits, 0);
    return { total, valides, sansChoix, sansQr, places, pris };
  }, [ov]);

  /* ─── Filtres onglet Élèves ─── */
  const [search, setSearch] = useState("");
  const [classeFilter, setClasseFilter] = useState("");
  const [onlyIncomplete, setOnlyIncomplete] = useState(false);
  const classesOfOv = useMemo(() => [...new Set((ov?.eleves ?? []).map((e) => e.classe || "Sans classe"))].sort(byClasse), [ov]);

  const groupes = useMemo(() => {
    if (!ov) return [];
    const q = search.trim().toLowerCase();
    const out = new Map<string, SpeOverview["eleves"]>();
    for (const e of ov.eleves) {
      const cl = e.classe || "Sans classe";
      if (classeFilter && cl !== classeFilter) continue;
      if (onlyIncomplete && e.valide) continue;
      if (q && !`${e.nom} ${e.prenom}`.toLowerCase().includes(q)) continue;
      (out.get(cl) ?? out.set(cl, []).get(cl)!).push(e);
    }
    return [...out.entries()].sort(([a], [b]) => byClasse(a, b));
  }, [ov, search, classeFilter, onlyIncomplete]);

  const profs = useMemo(() => (ov ? listProfs(ov) : []), [ov]);

  return (
    <div className="space-y-4">
      {msg && (
        <div role="status" className={`rounded-xl px-4 py-2 text-sm font-semibold ${msg.ok ? "bg-emerald-50 text-emerald-800" : "bg-rose-50 text-rose-800"}`}>
          {msg.text}
        </div>
      )}

      {/* Choix de la campagne */}
      <div className="flex flex-wrap items-center gap-2">
        {campagnes.map((x) => (
          <button
            key={x.id}
            type="button"
            onClick={() => setSelectedId(x.id)}
            className={`rounded-full px-3 py-1.5 text-xs font-bold ${x.id === selectedId ? "bg-slate-900 text-white" : "bg-white text-slate-700 ring-1 ring-slate-300"}`}
          >
            {x.title}
          </button>
        ))}
        <button type="button" className={btn} onClick={() => setCreating((v) => !v)}>
          {creating ? "Annuler" : "+ Nouvelle campagne"}
        </button>
      </div>

      {creating && (
        <div className={`${card} space-y-3`}>
          <h3 className="text-sm font-bold text-slate-900">Nouvelle campagne</h3>
          <input className={`${input} w-full`} placeholder="Titre (ex. Semaine de l'orientation — choix de spécialités)" value={nTitle} onChange={(e) => setNTitle(e.target.value)} />
          <div className="flex flex-wrap gap-3 text-sm">
            <label className="text-slate-700">
              Jour de l&apos;événement <input type="date" className={input} value={nEventDate} onChange={(e) => setNEventDate(e.target.value)} />
            </label>
            <label className="text-slate-700">
              Choix minimum{" "}
              <input type="number" min={1} max={20} className={`${input} w-16`} value={nMin} onChange={(e) => { const v = Number(e.target.value); setNMin(v); if (v > nMax) setNMax(v); }} />
            </label>
            <label className="text-slate-700">
              Maximum <input type="number" min={1} max={20} className={`${input} w-16`} value={nMax} onChange={(e) => setNMax(Number(e.target.value))} />
            </label>
            <label className="text-slate-700">
              Date limite des choix <input type="datetime-local" className={input} value={nDeadline} onChange={(e) => setNDeadline(e.target.value)} />
            </label>
          </div>
          <div>
            <div className="mb-1 text-xs font-bold text-slate-600">Classes concernées</div>
            <div className="flex flex-wrap gap-1.5">
              {classes.map((cl) => (
                <button
                  key={cl}
                  type="button"
                  onClick={() => setNClasses((cur) => (cur.includes(cl) ? cur.filter((x) => x !== cl) : [...cur, cl]))}
                  className={`rounded-md px-2 py-1 text-xs font-semibold ${nClasses.includes(cl) ? "bg-slate-900 text-white" : "bg-slate-100 text-slate-700"}`}
                >
                  {cl}
                </button>
              ))}
            </div>
          </div>
          <button type="button" disabled={busy || !nTitle.trim() || nClasses.length === 0} className={btnDark} onClick={createCampagne}>
            Créer la campagne
          </button>
        </div>
      )}

      {loaded && !c && campagnes.length === 0 && !creating && (
        <div className={`${card} text-sm text-slate-600`}>Aucune campagne pour l&apos;instant. Créez-en une pour que les élèves de seconde puissent choisir leurs spécialités.</div>
      )}

      {c && ov && stats && (
        <>
          {c.status === "brouillon" && (
            <div role="alert" className="flex flex-wrap items-center justify-between gap-3 rounded-2xl bg-amber-100 p-4 ring-2 ring-amber-400">
              <div>
                <div className="text-base font-bold text-amber-950">⚠ Les élèves ne peuvent pas encore choisir</div>
                <p className="mt-0.5 text-sm text-amber-900">
                  {ov.creneaux.length === 0
                    ? "Étape 1 : ajoutez les créneaux (onglet Créneaux). Étape 2 : ouvrez la campagne aux élèves."
                    : `La campagne est en brouillon. Les ${ov.creneaux.length} créneaux sont prêts : ouvrez-la pour que les QR codes permettent de choisir.`}
                </p>
              </div>
              <button
                type="button"
                className="rounded-xl bg-emerald-600 px-5 py-3 text-sm font-bold text-white hover:bg-emerald-700 disabled:cursor-not-allowed disabled:opacity-40"
                disabled={busy || ov.creneaux.length === 0}
                onClick={() => patchCampagne({ status: "ouverte" }, "Campagne ouverte : les élèves peuvent choisir.")}
              >
                Ouvrir aux élèves
              </button>
            </div>
          )}

          {/* En-tête de la campagne */}
          <div className={`${card} space-y-3`}>
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h2 className="text-lg font-bold text-slate-900">{c.title}</h2>
                <div className="mt-1 flex flex-wrap items-center gap-2 text-xs text-slate-600">
                  <span className={`rounded-full px-2 py-0.5 font-bold ${STATUS_LABEL[c.status].cls}`}>{STATUS_LABEL[c.status].text}</span>
                  {c.eventDate && (
                    <span>
                      📅 {new Date(`${c.eventDate}T12:00:00Z`).toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", timeZone: TZ })}
                    </span>
                  )}
                  <span>{c.minChoix === c.maxChoix ? `${c.minChoix} choix` : `${c.minChoix} à ${c.maxChoix} choix`}</span>
                  {c.deadline && <span>jusqu&apos;au {new Date(c.deadline).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short", timeZone: TZ })}</span>}
                  <span>{c.classes.join(", ")}</span>
                </div>
              </div>
              <div className="flex flex-wrap gap-2">
                {c.status === "close" && (
                  <button
                    type="button"
                    className={btnDark}
                    disabled={busy || ov.creneaux.length === 0}
                    onClick={() => patchCampagne({ status: "ouverte" }, "Campagne rouverte aux élèves.")}
                  >
                    Rouvrir aux élèves
                  </button>
                )}
                {c.status === "ouverte" && (
                  <button type="button" className={btn} disabled={busy} onClick={() => patchCampagne({ status: "close" }, "Campagne fermée : les élèves ne peuvent plus modifier.")}>
                    Fermer les choix
                  </button>
                )}
              </div>
            </div>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              <Stat label="Élèves ayant validé" value={`${stats.valides} / ${stats.total}`} tone={stats.valides === stats.total && stats.total > 0 ? "ok" : undefined} />
              <Stat label="Sans aucun choix" value={String(stats.sansChoix)} tone={stats.sansChoix > 0 ? "warn" : "ok"} />
              <Stat label="QR à générer" value={String(stats.sansQr)} tone={stats.sansQr > 0 ? "warn" : "ok"} />
              <Stat label="Places prises" value={`${stats.pris} / ${stats.places}`} />
            </div>
          </div>

          <ModuleTabNav<Section>
            tabs={[
              { id: "eleves", label: "Élèves" },
              { id: "creneaux", label: `Créneaux (${ov.creneaux.length})` },
              { id: "reglages", label: "Réglages" },
              { id: "exports", label: "Exports" },
            ]}
            active={section}
            onChange={setSection}
          />

          {/* ───────── Élèves ───────── */}
          {section === "eleves" && (
            <div className="space-y-3">
              <div className={`${card} flex flex-wrap items-center gap-3`}>
                <input className={`${input} w-52`} placeholder="Rechercher un élève…" value={search} onChange={(e) => setSearch(e.target.value)} />
                <select className={input} value={classeFilter} onChange={(e) => setClasseFilter(e.target.value)}>
                  <option value="">Toutes les classes</option>
                  {classesOfOv.map((cl) => <option key={cl} value={cl}>{cl}</option>)}
                </select>
                <label className="text-sm text-slate-700">
                  <input type="checkbox" checked={onlyIncomplete} onChange={(e) => setOnlyIncomplete(e.target.checked)} /> Non validés seulement
                </label>
              </div>

              {groupes.length === 0 && <div className={`${card} text-sm text-slate-600`}>Aucun élève ne correspond.</div>}

              {groupes.map(([cl, list]) => {
                const all = ov.eleves.filter((e) => (e.classe || "Sans classe") === cl);
                const valides = all.filter((e) => e.valide).length;
                const manquants = all.filter((e) => !e.qrEmis).length;
                return (
                  <div key={cl} className={`${card} space-y-2`}>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-baseline gap-2">
                        <h3 className="text-base font-bold text-slate-900">{cl}</h3>
                        <span className="text-xs text-slate-500">{valides} / {all.length} validés</span>
                      </div>
                      <div className="flex flex-wrap gap-2">
                        <button type="button" className={btnDark} disabled={busy} onClick={() => run(() => exportClassePdf(ov, cl), `PDF de la classe ${cl} téléchargé.`)}>
                          PDF de la classe
                        </button>
                        <button
                          type="button"
                          className={btn}
                          disabled={busy || manquants === 0}
                          title={manquants === 0 ? "Tous les élèves de la classe ont déjà un QR" : undefined}
                          onClick={() => generateQr({ onlyMissing: true, classe: cl })}
                        >
                          QR de la classe{manquants > 0 ? ` (${manquants})` : ""}
                        </button>
                        <button
                          type="button"
                          className={btn}
                          disabled={busy || valides === all.length}
                          title={
                            valides === all.length
                              ? "Tous les élèves de la classe ont validé"
                              : "PDF pour le professeur : les élèves sans choix ou en cours, avec leur QR à redistribuer"
                          }
                          onClick={() => relanceNonValides(cl)}
                        >
                          Relance non validés{valides < all.length ? ` (${all.length - valides})` : ""}
                        </button>
                      </div>
                    </div>
                    <div className="overflow-x-auto">
                      <table className="w-full text-left text-sm">
                        <thead className="text-[11px] uppercase tracking-wide text-slate-500">
                          <tr><th className="py-1 pr-3">Élève</th><th className="pr-3">État</th><th className="pr-3">Spécialités choisies</th><th className="text-right">QR</th></tr>
                        </thead>
                        <tbody>
                          {list.map((e) => {
                            const choix = choixParEleve.get(e.id) ?? [];
                            return (
                              <tr key={e.id} className="border-t border-slate-100 align-top">
                                <td className="py-1.5 pr-3 font-semibold text-slate-900">{e.nom.toUpperCase()} {e.prenom}</td>
                                <td className="pr-3 py-1.5">
                                  {e.valide ? (
                                    <span className="rounded-full bg-emerald-100 px-2 py-0.5 text-xs font-bold text-emerald-800">Validé</span>
                                  ) : e.nbChoix === 0 ? (
                                    <span className="rounded-full bg-rose-100 px-2 py-0.5 text-xs font-bold text-rose-800">Aucun choix</span>
                                  ) : (
                                    <span className="rounded-full bg-amber-100 px-2 py-0.5 text-xs font-bold text-amber-800">En cours {e.nbChoix}/{c.maxChoix}</span>
                                  )}
                                </td>
                                <td className="pr-3 py-1.5 text-xs text-slate-700">
                                  {choix.length === 0 ? "—" : choix.map((x) => `${x.spe} ${hm(x.startsAt)}`).join(" · ")}
                                </td>
                                <td className="whitespace-nowrap py-1.5 text-right">
                                  <button
                                    type="button"
                                    className={btn}
                                    disabled={busy}
                                    onClick={() =>
                                      generateQr(
                                        { onlyMissing: false, eleveId: e.id },
                                        e.qrEmis ? `${e.prenom} ${e.nom} a déjà un QR : l'ancien cessera de fonctionner. Continuer ?` : undefined,
                                      )
                                    }
                                  >
                                    {e.qrEmis ? "Nouveau QR" : "Générer le QR"}
                                  </button>
                                </td>
                              </tr>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {/* ───────── Créneaux ───────── */}
          {section === "creneaux" && (
            <div className="space-y-3">
              <div className={`${card} space-y-3`}>
                <h3 className="text-sm font-bold text-slate-900">Importer depuis un Excel</h3>
                <p className="text-xs text-slate-500">Colonnes : professeur (nom, prénom), spécialité, horaire (ex. 9h30-12h30). Chaque plage est découpée en groupes.</p>
                <input type="file" accept=".xlsx,.xls" onChange={(e) => e.target.files?.[0] && readExcel(e.target.files[0])} className="text-sm" />
                {imp && (
                  <div className="space-y-2 rounded-xl bg-slate-50 p-3">
                    <div className="text-xs text-slate-600">
                      {imp.rows.length} ligne(s) lues{imp.ignorees ? `, ${imp.ignorees} ignorée(s) (sans horaire)` : ""}.
                    </div>
                    <div className="flex flex-wrap items-end gap-3 text-sm">
                      <label>Jour <input type="date" className={input} value={impDate} onChange={(e) => setImpDate(e.target.value)} /></label>
                      <label>Durée d&apos;un groupe (min) <input type="number" min={5} className={`${input} w-16`} value={impDuree} onChange={(e) => setImpDuree(Number(e.target.value))} /></label>
                      <label>Durées spéciales <input className={`${input} w-32`} value={impSpeciales} onChange={(e) => setImpSpeciales(e.target.value)} /></label>
                      <label>Places par groupe <input type="number" min={1} className={`${input} w-16`} value={impPlaces} onChange={(e) => setImpPlaces(Number(e.target.value))} /></label>
                      <button type="button" className={btn} disabled={busy || !impDate} onClick={previewImport}>Aperçu</button>
                      <button type="button" className={btnDark} disabled={busy || !impDate || !impApercu || impApercu.nb === 0} onClick={doImport}>Créer les créneaux</button>
                    </div>
                    {impApercu && (
                      <div className="text-xs text-slate-700">
                        {impApercu.nb} créneau(x) seront créés.
                        {impApercu.erreurs.map((er) => <div key={er} className="text-amber-700">{er}</div>)}
                      </div>
                    )}
                  </div>
                )}
              </div>

              <div className={`${card} space-y-2`}>
                <h3 className="text-sm font-bold text-slate-900">Ajouter un créneau à la main</h3>
                <div className="flex flex-wrap items-end gap-2 text-sm">
                  <input className={`${input} w-28`} placeholder="Spé" value={cSpe} onChange={(e) => setCSpe(e.target.value)} />
                  <input className={`${input} w-44`} placeholder="Professeur" value={cProf} onChange={(e) => setCProf(e.target.value)} />
                  <input type="datetime-local" className={input} value={cStart} onChange={(e) => { setCStart(e.target.value); if (!cEnd) setCEnd(e.target.value); }} />
                  <input type="datetime-local" className={input} value={cEnd} onChange={(e) => setCEnd(e.target.value)} />
                  <input type="number" min={1} className={`${input} w-20`} value={cPlaces} onChange={(e) => setCPlaces(Number(e.target.value))} title="Places" />
                  <button type="button" className={btnDark} disabled={busy || !cSpe.trim() || !cStart || !cEnd} onClick={addCreneau}>Ajouter</button>
                </div>
              </div>

              <div className={`${card} overflow-x-auto`}>
                <table className="w-full text-left text-sm">
                  <thead className="text-[11px] uppercase tracking-wide text-slate-500">
                    <tr><th className="py-1 pr-3">Spé</th><th className="pr-3">Professeur</th><th className="pr-3">Jour</th><th className="pr-3">Horaire</th><th className="pr-3">Inscrits</th><th /></tr>
                  </thead>
                  <tbody>
                    {ov.creneaux.map((x) => (
                      <CreneauRow
                        key={x.id}
                        x={x}
                        open={openCreneau === x.id}
                        onToggle={() => setOpenCreneau(openCreneau === x.id ? null : x.id)}
                        inscrits={ov.inscritsParCreneau[x.id] || []}
                        busy={busy}
                        onPlaces={() => editPlaces(x)}
                        onDelete={() => removeCreneau(x)}
                        onRemoveEleve={(choixId) => run(async () => { await api(`/api/spe-choix/${c.id}/choix/${choixId}`, { method: "DELETE" }); await loadOv(c.id); }, "Élève retiré du créneau.")}
                      />
                    ))}
                    {ov.creneaux.length === 0 && <tr><td colSpan={6} className="py-4 text-center text-slate-500">Aucun créneau pour l&apos;instant.</td></tr>}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* ───────── Réglages ───────── */}
          {section === "reglages" && (
            <div className={`${card} space-y-4`}>
              <div className="flex flex-wrap items-end gap-4 text-sm">
                <label className="text-slate-700">Jour de l&apos;événement<br />
                  <input type="date" defaultValue={c.eventDate ?? ""} key={c.eventDate ?? "noday"} className={input} onBlur={(e) => patchCampagne({ eventDate: e.target.value || null })} />
                </label>
                <label className="text-slate-700">Choix minimum<br />
                  <input type="number" min={1} max={20} defaultValue={c.minChoix} key={`min${c.minChoix}`} className={`${input} w-20`} onBlur={(e) => Number(e.target.value) !== c.minChoix && patchCampagne({ minChoix: Number(e.target.value) })} />
                </label>
                <label className="text-slate-700">Choix maximum<br />
                  <input type="number" min={1} max={20} defaultValue={c.maxChoix} key={`max${c.maxChoix}`} className={`${input} w-20`} onBlur={(e) => Number(e.target.value) !== c.maxChoix && patchCampagne({ maxChoix: Number(e.target.value) })} />
                </label>
                <label className="text-slate-700">Date limite des choix<br />
                  <input type="datetime-local" defaultValue={toLocalInput(c.deadline)} key={c.deadline ?? "none"} className={input} onBlur={(e) => patchCampagne({ deadline: e.target.value ? new Date(e.target.value).toISOString() : null })} />
                </label>
              </div>
              <div>
                <div className="mb-1 text-xs font-bold text-slate-600">Classes concernées</div>
                <div className="flex flex-wrap gap-1.5">
                  {classes.map((cl) => (
                    <button
                      key={cl}
                      type="button"
                      disabled={busy}
                      onClick={() => patchCampagne({ classes: c.classes.includes(cl) ? c.classes.filter((x) => x !== cl) : [...c.classes, cl] })}
                      className={`rounded-md px-2 py-1 text-xs font-semibold ${c.classes.includes(cl) ? "bg-slate-900 text-white" : "bg-slate-100 text-slate-700"}`}
                    >
                      {cl}
                    </button>
                  ))}
                </div>
              </div>
              <div className="border-t border-slate-100 pt-3">
                <button
                  type="button"
                  className={btnDanger}
                  disabled={busy}
                  onClick={() => {
                    if (window.confirm("Supprimer cette campagne, ses créneaux et tous les choix des élèves ? Cette action est définitive.")) {
                      run(async () => {
                        await api(`/api/spe-choix/${c.id}`, { method: "DELETE" });
                        const l = await loadList();
                        setSelectedId(l[0]?.id ?? null);
                      }, "Campagne supprimée.");
                    }
                  }}
                >
                  Supprimer la campagne
                </button>
              </div>
            </div>
          )}

          {/* ───────── Exports ───────── */}
          {section === "exports" && (
            <div className="grid gap-3 md:grid-cols-2">
              <div className={`${card} space-y-2`}>
                <h3 className="text-sm font-bold text-slate-900">Pour les professeurs</h3>
                <p className="text-xs text-slate-500">Qui ai-je dans chaque créneau ? Une section par professeur, avec les élèves à cocher.</p>
                <div className="flex flex-wrap gap-2">
                  <button type="button" className={btnDark} disabled={busy || ov.creneaux.length === 0} onClick={() => run(() => exportProfPlanningPdf(ov), "PDF des professeurs téléchargé.")}>
                    PDF de tous les professeurs
                  </button>
                  <select className={input} value="" disabled={busy || ov.creneaux.length === 0} onChange={(e) => e.target.value && run(() => exportProfPlanningPdf(ov, e.target.value), "PDF téléchargé.")}>
                    <option value="">Un seul professeur…</option>
                    {profs.map((p) => <option key={p} value={p}>{p}</option>)}
                  </select>
                </div>
              </div>
              <div className={`${card} space-y-2`}>
                <h3 className="text-sm font-bold text-slate-900">Pour les classes</h3>
                <p className="text-xs text-slate-500">Quelles spécialités chaque élève a-t-il prises ? Une page par classe.</p>
                <div className="flex flex-wrap gap-2">
                  <button type="button" className={btnDark} disabled={busy || ov.eleves.length === 0} onClick={() => run(() => exportClassePdf(ov), "PDF des classes téléchargé.")}>
                    PDF de toutes les classes
                  </button>
                  <select className={input} value="" disabled={busy || ov.eleves.length === 0} onChange={(e) => e.target.value && run(() => exportClassePdf(ov, e.target.value), "PDF téléchargé.")}>
                    <option value="">Une seule classe…</option>
                    {classesOfOv.map((cl) => <option key={cl} value={cl}>{cl}</option>)}
                  </select>
                </div>
              </div>
              <div className={`${card} space-y-2`}>
                <h3 className="text-sm font-bold text-slate-900">QR codes</h3>
                <p className="text-xs text-slate-500">Les QR déjà imprimés restent valables. Pour un seul élève ou une seule classe, utilisez l&apos;onglet Élèves.</p>
                <div className="flex flex-wrap gap-2">
                  <button type="button" className={btnDark} disabled={busy || stats.sansQr === 0} onClick={() => generateQr({ onlyMissing: true })}>
                    QR des élèves sans QR ({stats.sansQr})
                  </button>
                  <button
                    type="button"
                    className={btnDanger}
                    disabled={busy}
                    onClick={() => generateQr({ onlyMissing: false }, "Tous les QR déjà imprimés cesseront de fonctionner. Continuer ?")}
                  >
                    Tout régénérer
                  </button>
                </div>
              </div>
              <div className={`${card} space-y-2`}>
                <h3 className="text-sm font-bold text-slate-900">Relance des élèves non validés</h3>
                <p className="text-xs text-slate-500">
                  Seulement les élèves sans aucun choix ou en cours, classe par classe : une liste pour le professeur puis leurs QR à redistribuer.
                  Leur ancien QR cesse de fonctionner, leurs choix déjà faits sont gardés.
                </p>
                <div className="flex flex-wrap gap-2">
                  <button type="button" className={btnDark} disabled={busy || stats.valides === stats.total} onClick={() => relanceNonValides()}>
                    Toutes les classes ({stats.total - stats.valides})
                  </button>
                  <select className={input} value="" disabled={busy || stats.valides === stats.total} onChange={(e) => e.target.value && relanceNonValides(e.target.value)}>
                    <option value="">Une seule classe…</option>
                    {classesOfOv.map((cl) => <option key={cl} value={cl}>{cl}</option>)}
                  </select>
                </div>
              </div>
              <div className={`${card} space-y-2`}>
                <h3 className="text-sm font-bold text-slate-900">Tableur</h3>
                <p className="text-xs text-slate-500">Inscrits par créneau et suivi des élèves, dans un fichier Excel.</p>
                <button type="button" className={btnDark} onClick={exportXlsx}>Exporter en Excel</button>
              </div>
            </div>
          )}
        </>
      )}
    </div>
  );
}

function CreneauRow({
  x, open, onToggle, inscrits, busy, onPlaces, onDelete, onRemoveEleve,
}: {
  x: SpeCreneauView;
  open: boolean;
  onToggle: () => void;
  inscrits: SpeOverview["inscritsParCreneau"][string];
  busy: boolean;
  onPlaces: () => void;
  onDelete: () => void;
  onRemoveEleve: (choixId: string) => void;
}) {
  const full = x.inscrits >= x.places;
  return (
    <>
      <tr className="cursor-pointer border-t border-slate-100 hover:bg-slate-50" onClick={onToggle}>
        <td className="py-1.5 pr-3 font-semibold text-slate-900">{x.spe}</td>
        <td className="pr-3">{x.prof || "—"}</td>
        <td className="pr-3">{dayFr(x.startsAt)}</td>
        <td className="pr-3">{hm(x.startsAt)}-{hm(x.endsAt)}</td>
        <td className={`pr-3 font-semibold ${full ? "text-rose-700" : "text-slate-800"}`}>{x.inscrits} / {x.places}</td>
        <td onClick={(e) => e.stopPropagation()} className="whitespace-nowrap text-right">
          <button type="button" className={btn} disabled={busy} onClick={onPlaces}>Places</button>{" "}
          <button type="button" className={btnDanger} disabled={busy} onClick={onDelete}>Supprimer</button>
        </td>
      </tr>
      {open && (
        <tr>
          <td colSpan={6} className="bg-slate-50 px-3 py-2">
            {inscrits.length === 0 ? (
              <span className="text-sm text-slate-500">Aucun élève inscrit.</span>
            ) : (
              <ul className="space-y-1 text-sm">
                {inscrits.map((e) => (
                  <li key={e.choixId} className="flex items-center justify-between gap-2">
                    <span>{e.classe} · {e.nom} {e.prenom}</span>
                    <button type="button" className="text-xs font-bold text-rose-700" disabled={busy} onClick={() => onRemoveEleve(e.choixId)}>Retirer</button>
                  </li>
                ))}
              </ul>
            )}
          </td>
        </tr>
      )}
    </>
  );
}
