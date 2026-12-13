"use client";

import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  SettingsLoading,
  SettingsNotice,
  SettingsSection,
  settingsInputClass,
} from "@/app/components/settings/SettingsChrome";
import { useModalDialog } from "@/app/hooks/useModalDialog";
import {
  COLONNES_EXCEL,
  NIVEAUX_LIBELLES,
  annuaireVersLignes,
  lignesVersAnnuaire,
  lireEmails,
  nettoyerAnnuaire,
  nettoyerEntree,
  normaliser,
  nouvelIdAnnuaire,
  rapprocherComptes,
  trouverCompte,
  type AnnuaireEntree,
  type AnnuaireNiveau,
  type CompteAnnuaire,
} from "@/app/lib/annuaire-appel";

/**
 * Paramètres → Annuaire téléphonique : la liste utilisée par « Qui contacter ? ».
 * Cartes par personne (rangées par groupe), modification dans une fenêtre ;
 * chaque changement est enregistré tout de suite.
 */

const champ = `${settingsInputClass} mt-1`;
const bouton =
  "whitespace-nowrap rounded-2xl border border-white/70 bg-white/70 px-4 py-2 text-sm font-semibold text-slate-700 shadow-sm hover:bg-white disabled:opacity-40";

function vide(): AnnuaireEntree {
  return {
    id: nouvelIdAnnuaire(),
    prenom: "",
    nom: "",
    fonction: "",
    groupe: "",
    niveau: "",
    poste: "",
    portable: "",
    autre: "",
    emails: [],
    motsCles: [],
    compteId: "",
  };
}

function nomFiche(e: AnnuaireEntree): string {
  return e.prenom ? `${e.prenom} ${e.nom.toUpperCase()}` : e.nom;
}

function nomCompte(c: CompteAnnuaire): string {
  return [c.prenom, c.nom.toUpperCase()].filter(Boolean).join(" ") || c.email;
}

export default function AnnuaireTelephonesPanel() {
  const [entrees, setEntrees] = useState<AnnuaireEntree[]>([]);
  const [comptes, setComptes] = useState<CompteAnnuaire[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [filtre, setFiltre] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [edition, setEdition] = useState<{ entree: AnnuaireEntree; nouvelle: boolean } | null>(null);
  const fichierRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    (async () => {
      try {
        const res = await fetch("/api/settings/annuaire-telephones", { cache: "no-store" });
        const j = await res.json().catch(() => ({}));
        if (!res.ok) throw new Error(j.error || "Chargement impossible.");
        setEntrees(nettoyerAnnuaire(j.entrees));
        setComptes(Array.isArray(j.comptes) ? (j.comptes as CompteAnnuaire[]) : []);
      } catch (e) {
        setError(e instanceof Error ? e.message : "Chargement impossible.");
      } finally {
        setLoading(false);
      }
    })();
  }, []);

  const compteParId = useMemo(() => new Map(comptes.map((c) => [c.id, c])), [comptes]);
  const groupesConnus = useMemo(
    () => [...new Set(entrees.map((e) => e.groupe).filter(Boolean))].sort((a, b) => a.localeCompare(b, "fr")),
    [entrees],
  );
  const personnes = entrees.filter((e) => e.prenom);
  const nbLiees = personnes.filter((e) => compteParId.has(e.compteId)).length;

  /** Fiches filtrées, rangées par groupe (ordre d'apparition des groupes). */
  const sections = useMemo(() => {
    const f = normaliser(filtre);
    const visibles = f
      ? entrees.filter((e) => {
          const compte = compteParId.get(e.compteId);
          return normaliser(
            [e.prenom, e.nom, e.fonction, e.groupe, e.poste, e.portable, e.autre, ...e.emails, ...e.motsCles, compte?.email ?? ""].join(" "),
          ).includes(f);
        })
      : entrees;
    const parGroupe = new Map<string, AnnuaireEntree[]>();
    for (const e of visibles) {
      const g = e.groupe || "Sans groupe";
      parGroupe.set(g, [...(parGroupe.get(g) ?? []), e]);
    }
    return [...parGroupe];
  }, [entrees, filtre, compteParId]);

  /** Enregistre la liste complète ; renvoie vrai si c'est bon. */
  async function enregistrer(liste: AnnuaireEntree[], message: string): Promise<boolean> {
    setSaving(true);
    setError(null);
    setMsg(null);
    try {
      const res = await fetch("/api/settings/annuaire-telephones", {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ entrees: liste }),
      });
      const j = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(j.error || "Enregistrement impossible.");
      setEntrees(nettoyerAnnuaire(j.entrees));
      setMsg(message);
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : "Enregistrement impossible.");
      return false;
    } finally {
      setSaving(false);
    }
  }

  async function validerFiche(e: AnnuaireEntree) {
    const propre = nettoyerEntree(e);
    if (!propre) {
      setError("Indiquez au moins un nom.");
      return;
    }
    const existe = entrees.some((x) => x.id === propre.id);
    const liste = existe ? entrees.map((x) => (x.id === propre.id ? propre : x)) : [propre, ...entrees];
    if (await enregistrer(liste, `${nomFiche(propre)} : enregistré.`)) setEdition(null);
  }

  async function supprimer(e: AnnuaireEntree) {
    if (!window.confirm(`Retirer ${nomFiche(e)} de l'annuaire ?`)) return;
    if (await enregistrer(entrees.filter((x) => x.id !== e.id), `${nomFiche(e)} : retiré de l'annuaire.`)) {
      setEdition(null);
    }
  }

  async function rapprocherTout() {
    if (comptes.length === 0) {
      setError("Aucun compte du personnel trouvé pour cet établissement.");
      return;
    }
    const r = rapprocherComptes(entrees, comptes);
    if (r.liees === 0) {
      setMsg(
        r.sansCompte > 0
          ? `Aucune nouvelle liaison : ${r.sansCompte} personne${r.sansCompte > 1 ? "s" : ""} sans compte trouvé (à lier à la main avec « Modifier »).`
          : "Toutes les personnes sont déjà liées.",
      );
      return;
    }
    await enregistrer(
      r.entrees,
      `${r.liees} personne${r.liees > 1 ? "s" : ""} liée${r.liees > 1 ? "s" : ""} à son compte ScolIA.` +
        (r.sansCompte > 0 ? ` ${r.sansCompte} sans compte trouvé (à lier à la main).` : ""),
    );
  }

  async function importer(fichier: File) {
    setError(null);
    setMsg(null);
    try {
      const XLSX = await import("xlsx");
      const wb = XLSX.read(await fichier.arrayBuffer(), { type: "array" });
      const feuille = wb.Sheets[wb.SheetNames[0]];
      if (!feuille) throw new Error("Fichier vide.");
      const lignes = XLSX.utils.sheet_to_json<Record<string, unknown>>(feuille, { defval: "" });
      const nouvelles = lignesVersAnnuaire(lignes);
      if (nouvelles.length === 0) {
        throw new Error(`Aucune fiche trouvée. Colonnes attendues : ${COLONNES_EXCEL.join(", ")}.`);
      }
      const remplacer =
        entrees.length === 0 ||
        window.confirm(
          `${nouvelles.length} fiches trouvées.\n\nOK : remplacer l'annuaire actuel (${entrees.length} fiches).\nAnnuler : les ajouter à la suite.`,
        );
      const r = rapprocherComptes(remplacer ? nouvelles : [...entrees, ...nouvelles], comptes);
      await enregistrer(
        r.entrees,
        `${nouvelles.length} fiches importées, ${r.liees} liée${r.liees > 1 ? "s" : ""} à un compte ScolIA.`,
      );
    } catch (e) {
      setError(e instanceof Error ? e.message : "Import impossible.");
    }
  }

  async function exporter() {
    const XLSX = await import("xlsx");
    const ws = XLSX.utils.json_to_sheet(annuaireVersLignes(entrees), { header: [...COLONNES_EXCEL] });
    const wb = XLSX.utils.book_new();
    XLSX.utils.book_append_sheet(wb, ws, "Annuaire");
    XLSX.writeFile(wb, "annuaire-telephones.xlsx");
  }

  if (loading) return <SettingsLoading label="Chargement de l'annuaire…" />;

  return (
    <SettingsSection
      icon="📞"
      title="Annuaire téléphonique"
      description={
        <>
          La liste utilisée par <strong>« Qui contacter ? »</strong> dans le menu de gauche (tout le
          personnel sauf les professeurs). Chaque modification est enregistrée tout de suite.
        </>
      }
    >
      {error ? <SettingsNotice tone="error">{error}</SettingsNotice> : null}
      {msg ? <SettingsNotice tone="ok">{msg}</SettingsNotice> : null}

      <div className="flex flex-col gap-3 xl:flex-row xl:items-center">
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => setEdition({ entree: vide(), nouvelle: true })}
            className="whitespace-nowrap rounded-2xl bg-[var(--dash-primary)] px-4 py-2 text-sm font-semibold text-white shadow-sm"
          >
            + Ajouter
          </button>
          <button type="button" onClick={() => void rapprocherTout()} disabled={saving || entrees.length === 0} className={bouton}
            title="Lier chaque personne à son compte ScolIA (même prénom et même nom)">
            Lier aux comptes ScolIA
          </button>
          <button type="button" onClick={() => fichierRef.current?.click()} disabled={saving} className={bouton}>
            Importer Excel
          </button>
          <button type="button" onClick={() => void exporter()} disabled={entrees.length === 0} className={bouton}>
            Exporter Excel
          </button>
          <input
            ref={fichierRef}
            type="file"
            accept=".xlsx,.xls,.csv"
            className="hidden"
            onChange={(e) => {
              const f = e.target.files?.[0];
              e.target.value = "";
              if (f) void importer(f);
            }}
          />
        </div>
        <div className="flex flex-1 flex-wrap items-center gap-x-3 gap-y-2 xl:flex-nowrap xl:justify-end">
          <span className="whitespace-nowrap text-xs text-slate-500">
            {entrees.length} fiche{entrees.length > 1 ? "s" : ""} · {nbLiees}/{personnes.length} liée
            {nbLiees > 1 ? "s" : ""} à un compte
          </span>
          <input
            value={filtre}
            onChange={(e) => setFiltre(e.target.value)}
            placeholder="Rechercher un nom, un numéro, un e-mail…"
            className={`${settingsInputClass} mt-0 w-full basis-full sm:basis-auto sm:min-w-64 sm:flex-1 xl:w-80 xl:flex-none`}
            aria-label="Rechercher dans l'annuaire"
          />
        </div>
      </div>

      {entrees.length === 0 ? (
        <p className="rounded-2xl border border-dashed border-slate-300 p-6 text-center text-sm text-slate-500">
          L&apos;annuaire est vide. Ajoutez des fiches une par une ou importez un fichier Excel (colonnes :{" "}
          {COLONNES_EXCEL.join(", ")}).
        </p>
      ) : sections.length === 0 ? (
        <p className="text-sm text-slate-500">Aucune fiche ne correspond à « {filtre} ».</p>
      ) : (
        <div className="space-y-6">
          {sections.map(([groupe, liste]) => (
            <section key={groupe}>
              <h3 className="mb-2 px-1 text-[11px] font-bold uppercase tracking-[0.14em] text-slate-500">
                {groupe} <span className="font-normal">({liste.length})</span>
              </h3>
              <ul className="grid gap-3 sm:grid-cols-2 xl:grid-cols-3 2xl:grid-cols-4">
                {liste.map((e) => (
                  <CarteFiche
                    key={e.id}
                    entree={e}
                    compte={compteParId.get(e.compteId) ?? null}
                    onModifier={() => setEdition({ entree: e, nouvelle: false })}
                  />
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}

      {edition && typeof document !== "undefined"
        ? createPortal(
            <FenetreFiche
              entree={edition.entree}
              nouvelle={edition.nouvelle}
              comptes={comptes}
              groupes={groupesConnus}
              saving={saving}
              erreur={error}
              onAnnuler={() => setEdition(null)}
              onValider={(e) => void validerFiche(e)}
              onSupprimer={edition.nouvelle ? null : () => void supprimer(edition.entree)}
            />,
            document.body,
          )
        : null}
    </SettingsSection>
  );
}

function CarteFiche({
  entree: e,
  compte,
  onModifier,
}: {
  entree: AnnuaireEntree;
  compte: CompteAnnuaire | null;
  onModifier: () => void;
}) {
  const emails = lireEmails(compte?.email ? [compte.email] : [], e.emails);
  const numeros = [
    e.poste ? `Poste ${e.poste}` : "",
    e.portable ? `Portable ${e.portable}` : "",
    e.autre ? e.autre : "",
  ].filter(Boolean);
  return (
    <li className="flex flex-col rounded-2xl border border-white/80 bg-white/75 p-4 shadow-sm">
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <p className="font-semibold text-slate-900">{nomFiche(e)}</p>
          <p className="text-sm text-slate-600">
            {e.fonction || <span className="italic text-slate-400">Fonction non renseignée</span>}
            {e.niveau ? (
              <span className="ml-1.5 rounded-full bg-slate-100 px-2 py-0.5 text-[11px] font-semibold text-slate-600">
                {NIVEAUX_LIBELLES[e.niveau]}
              </span>
            ) : null}
          </p>
        </div>
        <button
          type="button"
          onClick={onModifier}
          className="shrink-0 rounded-xl px-3 py-1.5 text-sm font-semibold text-[var(--dash-primary)] hover:bg-slate-100"
        >
          Modifier
        </button>
      </div>

      {numeros.length > 0 ? (
        <div className="mt-3 flex flex-wrap gap-1.5">
          {numeros.map((n) => (
            <span key={n} className="rounded-lg bg-slate-900 px-2.5 py-1 text-sm font-semibold text-white">
              📞 {n}
            </span>
          ))}
        </div>
      ) : null}

      {emails.length > 0 ? (
        <ul className="mt-2 space-y-1">
          {emails.map((m) => (
            <li key={m} className="break-all text-sm text-slate-700">
              ✉️ {m}
            </li>
          ))}
        </ul>
      ) : null}

      {e.prenom ? (
        <p className={`mt-auto pt-3 text-xs ${compte ? "text-emerald-700" : "text-amber-700"}`}>
          {compte ? `✓ Compte ScolIA : ${nomCompte(compte)}` : "Pas lié à un compte ScolIA"}
        </p>
      ) : null}
    </li>
  );
}

function FenetreFiche({
  entree,
  nouvelle,
  comptes,
  groupes,
  saving,
  erreur,
  onAnnuler,
  onValider,
  onSupprimer,
}: {
  entree: AnnuaireEntree;
  nouvelle: boolean;
  comptes: CompteAnnuaire[];
  groupes: string[];
  saving: boolean;
  erreur: string | null;
  onAnnuler: () => void;
  onValider: (e: AnnuaireEntree) => void;
  onSupprimer: (() => void) | null;
}) {
  const { panelRef } = useModalDialog(true, onAnnuler);
  const [f, setF] = useState<AnnuaireEntree>(entree);
  const [emails, setEmails] = useState<string[]>(entree.emails.length ? entree.emails : [""]);
  const [motsCles, setMotsCles] = useState(entree.motsCles.join(", "));
  const compte = comptes.find((c) => c.id === f.compteId) ?? null;
  const proposition = !f.compteId && f.prenom && f.nom ? trouverCompte(f, comptes) : null;

  const maj = (patch: Partial<AnnuaireEntree>) => setF((x) => ({ ...x, ...patch }));
  const emailsInvalides = emails.filter((m) => m.trim() && lireEmails(m).length === 0);

  function valider(ev: React.FormEvent) {
    ev.preventDefault();
    onValider({
      ...f,
      emails: emails.map((m) => m.trim()).filter(Boolean),
      motsCles: motsCles.split(",").map((m) => m.trim()).filter(Boolean),
    });
  }

  return (
    <div
      className="fixed inset-0 z-[200] flex items-end justify-center bg-black/40 sm:items-center sm:p-4"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onAnnuler();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="fiche-annuaire-titre"
        className="flex max-h-[92vh] w-full max-w-2xl flex-col overflow-hidden rounded-t-3xl bg-white shadow-2xl sm:rounded-3xl"
      >
        <form onSubmit={valider} className="flex min-h-0 flex-1 flex-col">
          <div className="flex items-center gap-2 border-b border-slate-100 px-5 py-4">
            <h2 id="fiche-annuaire-titre" data-modal-title tabIndex={-1} className="flex-1 text-lg font-bold text-slate-900 outline-none">
              {nouvelle ? "Nouvelle fiche" : nomFiche(entree)}
            </h2>
            <button type="button" onClick={onAnnuler} aria-label="Fermer" className="rounded-full px-2 text-2xl leading-none text-slate-400 hover:text-slate-700">
              ×
            </button>
          </div>

          <div className="min-h-0 flex-1 space-y-5 overflow-y-auto px-5 py-4">
            {erreur ? <SettingsNotice tone="error">{erreur}</SettingsNotice> : null}

            <fieldset className="grid gap-3 sm:grid-cols-2">
              <label className="text-sm font-medium text-slate-700">
                Prénom <span className="font-normal text-slate-400">(vide pour un lieu ou un service)</span>
                <input className={champ} value={f.prenom} onChange={(e) => maj({ prenom: e.target.value })} />
              </label>
              <label className="text-sm font-medium text-slate-700">
                Nom, ou nom du service
                <input className={champ} value={f.nom} onChange={(e) => maj({ nom: e.target.value })} required />
              </label>
              <label className="text-sm font-medium text-slate-700 sm:col-span-2">
                Fonction
                <input className={champ} value={f.fonction} placeholder="ex. Salaires et bulletins de paie"
                  onChange={(e) => maj({ fonction: e.target.value })} />
              </label>
              <label className="text-sm font-medium text-slate-700">
                Groupe
                <input className={champ} value={f.groupe} list="annuaire-groupes" placeholder="ex. Comptabilité"
                  onChange={(e) => maj({ groupe: e.target.value })} />
                <datalist id="annuaire-groupes">
                  {groupes.map((g) => (
                    <option key={g} value={g} />
                  ))}
                </datalist>
              </label>
              <label className="text-sm font-medium text-slate-700">
                Niveau <span className="font-normal text-slate-400">(pour départager)</span>
                <select className={champ} value={f.niveau} onChange={(e) => maj({ niveau: e.target.value as AnnuaireNiveau })}>
                  <option value="">Aucun</option>
                  {Object.entries(NIVEAUX_LIBELLES).map(([v, l]) => (
                    <option key={v} value={v}>{l}</option>
                  ))}
                </select>
              </label>
            </fieldset>

            <fieldset className="grid gap-3 sm:grid-cols-3">
              <legend className="mb-2 text-sm font-semibold text-slate-900">Téléphones</legend>
              <label className="text-sm font-medium text-slate-700">
                Poste
                <input className={champ} value={f.poste} inputMode="tel" onChange={(e) => maj({ poste: e.target.value })} />
              </label>
              <label className="text-sm font-medium text-slate-700">
                Portable
                <input className={champ} value={f.portable} inputMode="tel" onChange={(e) => maj({ portable: e.target.value })} />
              </label>
              <label className="text-sm font-medium text-slate-700">
                Autre numéro
                <input className={champ} value={f.autre} inputMode="tel" onChange={(e) => maj({ autre: e.target.value })} />
              </label>
            </fieldset>

            {f.prenom ? (
              <fieldset>
                <legend className="mb-2 text-sm font-semibold text-slate-900">Compte ScolIA</legend>
                <select className={`${champ} mt-0`} value={compte ? f.compteId : ""} aria-label="Compte ScolIA"
                  onChange={(e) => maj({ compteId: e.target.value })}>
                  <option value="">Pas de compte lié</option>
                  {comptes.map((c) => (
                    <option key={c.id} value={c.id}>
                      {nomCompte(c)}{c.email ? ` — ${c.email}` : ""}
                    </option>
                  ))}
                </select>
                {proposition ? (
                  <button type="button" onClick={() => maj({ compteId: proposition.id })}
                    className="mt-2 rounded-xl bg-emerald-50 px-3 py-1.5 text-sm font-semibold text-emerald-800 hover:bg-emerald-100">
                    Lier à {nomCompte(proposition)} ({proposition.email})
                  </button>
                ) : null}
                <p className="mt-1.5 text-xs text-slate-500">
                  Lié, l&apos;e-mail de connexion et la photo de la personne s&apos;affichent automatiquement.
                </p>
              </fieldset>
            ) : null}

            <fieldset>
              <legend className="mb-2 text-sm font-semibold text-slate-900">E-mails</legend>
              {compte?.email ? (
                <p className="mb-2 break-all rounded-xl bg-slate-50 px-3 py-2 text-sm text-slate-600">
                  ✉️ {compte.email} <span className="text-xs text-slate-400">(e-mail du compte, automatique)</span>
                </p>
              ) : null}
              <div className="space-y-2">
                {emails.map((m, i) => (
                  <div key={i} className="flex items-center gap-2">
                    <input
                      className={`${champ} mt-0 flex-1`}
                      type="email"
                      value={m}
                      placeholder="prenom.nom@…"
                      aria-label={`E-mail ${i + 1}`}
                      onChange={(e) => setEmails((l) => l.map((x, j) => (j === i ? e.target.value : x)))}
                    />
                    <button type="button" aria-label="Retirer cet e-mail"
                      onClick={() => setEmails((l) => (l.length > 1 ? l.filter((_, j) => j !== i) : [""]))}
                      className="rounded-lg px-2 py-1 text-sm text-slate-400 hover:bg-slate-100 hover:text-red-600">
                      Retirer
                    </button>
                  </div>
                ))}
              </div>
              {emails.length < 5 ? (
                <button type="button" onClick={() => setEmails((l) => [...l, ""])}
                  className="mt-2 text-sm font-semibold text-[var(--dash-primary)] hover:underline">
                  + Ajouter un e-mail
                </button>
              ) : null}
              {emailsInvalides.length > 0 ? (
                <p className="mt-1 text-xs text-red-600">Adresse incorrecte : {emailsInvalides.join(", ")}</p>
              ) : null}
            </fieldset>

            <label className="block text-sm font-medium text-slate-700">
              Mots-clés <span className="font-normal text-slate-400">(séparés par des virgules, aident la recherche)</span>
              <input className={champ} value={motsCles} placeholder="ex. paie, salaires"
                onChange={(e) => setMotsCles(e.target.value)} />
            </label>
          </div>

          <div className="flex flex-wrap items-center gap-2 border-t border-slate-100 px-5 py-4">
            {onSupprimer ? (
              <button type="button" onClick={onSupprimer} disabled={saving}
                className="rounded-2xl px-3 py-2 text-sm font-semibold text-red-600 hover:bg-red-50 disabled:opacity-40">
                Retirer de l&apos;annuaire
              </button>
            ) : null}
            <span className="flex-1" />
            <button type="button" onClick={onAnnuler} className="rounded-2xl px-4 py-2 text-sm font-semibold text-slate-600 hover:bg-slate-100">
              Annuler
            </button>
            <button type="submit" disabled={saving || emailsInvalides.length > 0 || !f.nom.trim()}
              className="rounded-2xl bg-[var(--dash-primary)] px-5 py-2 text-sm font-semibold text-white shadow-sm disabled:opacity-50">
              {saving ? "Enregistrement…" : "Enregistrer"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
