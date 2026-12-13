"use client";

import { useRef, useState } from "react";
import ModuleButton from "@/app/components/module-chrome/ModuleButton";
import ModuleCard from "@/app/components/module-chrome/ModuleCard";
import ModulePageHeader from "@/app/components/module-chrome/ModulePageHeader";
import ModulePageShell from "@/app/components/module-chrome/ModulePageShell";
import { dash } from "@/app/lib/dashboard-brand";
import type { Liste } from "@/app/lib/masques/liste";
import type { Retouche } from "@/app/lib/masques/pdf";
import { CAPACITE } from "@/app/lib/masques/geometrie";

const TAILLE_MAX_FICHIER = 5 * 1024 * 1024;

/**
 * La liste reste dans la mémoire de l’onglet : aucun appel serveur, aucun stockage, aucun journal.
 * Ne pas ajouter de fetch ni de console.log sur ces données.
 */
export default function MasquesPage() {
  const [liste, setListe] = useState<Liste | null>(null);
  const [retouches, setRetouches] = useState<Retouche[]>([]);
  const [erreur, setErreur] = useState("");
  const [occupe, setOccupe] = useState(false);
  const [survol, setSurvol] = useState(false);
  const champ = useRef<HTMLInputElement>(null);
  const demande = useRef(0);

  async function charger(fichier: File | undefined) {
    if (!fichier) return;
    const numero = ++demande.current;
    setListe(null);
    setRetouches([]);
    setErreur("");
    if (!/\.(xlsx|csv)$/i.test(fichier.name)) {
      setErreur("Format non pris en charge : déposez un fichier Excel (.xlsx) ou CSV (.csv).");
      return;
    }
    if (fichier.size > TAILLE_MAX_FICHIER) {
      setErreur("Fichier trop volumineux (5 Mo maximum).");
      return;
    }
    setOccupe(true);
    try {
      const [{ lireListe }, { genererMasques }] = await Promise.all([
        import("@/app/lib/masques/liste"),
        import("@/app/lib/masques/pdf"),
      ]);
      const lue = lireListe(new Uint8Array(await fichier.arrayBuffer()), fichier.name);
      // Mise en page à blanc : les noms retouchés sont signalés avant le téléchargement.
      const { retouches: signalees } = genererMasques(lue.classes);
      if (numero !== demande.current) return;
      setListe(lue);
      setRetouches(signalees);
    } catch (e) {
      if (numero === demande.current) setErreur(e instanceof Error ? e.message : "Fichier illisible.");
    } finally {
      if (numero === demande.current) setOccupe(false);
    }
  }

  async function telecharger() {
    if (!liste) return;
    try {
      const { genererMasques } = await import("@/app/lib/masques/pdf");
      genererMasques(liste.classes).doc.save("masques-telephones.pdf");
    } catch {
      setErreur("La création du PDF a échoué. Rechargez la page et réessayez.");
    }
  }

  function effacer() {
    demande.current++;
    setListe(null);
    setRetouches([]);
    setErreur("");
    setOccupe(false);
  }

  const surchargees = liste?.classes.filter((c) => c.eleves.length > CAPACITE) ?? [];

  return (
    <ModulePageShell maxWidthClass="max-w-[1000px]">
      <ModulePageHeader
        eyebrow="Services"
        title="Masques des boîtes à téléphones"
        description="Déposez la liste des élèves, téléchargez les masques en carton à imprimer : 2 feuilles A4 par classe."
      />

      <div className="flex flex-col gap-5">
        <ModuleCard bodyClassName="flex flex-col gap-4 p-5 sm:p-6">
          <p className={`text-sm ${dash.textMid}`}>
            La liste est traitée sur cet ordinateur uniquement : elle n’est ni envoyée au serveur ni enregistrée.
          </p>
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setSurvol(true);
            }}
            onDragLeave={() => setSurvol(false)}
            onDrop={(e) => {
              e.preventDefault();
              setSurvol(false);
              void charger(e.dataTransfer.files[0]);
            }}
            className={`flex flex-col items-center gap-3 rounded-2xl border-2 border-dashed p-8 text-center ${
              survol ? "border-slate-500 bg-slate-50" : "border-slate-300"
            }`}
          >
            <p className={`text-sm font-semibold ${dash.ink}`}>
              Glissez ici le fichier Excel (.xlsx) ou CSV
            </p>
            <p className={`text-xs ${dash.textMid}`}>Colonnes attendues : Classe, Nom, Prénom</p>
            <ModuleButton variant="secondary" onClick={() => champ.current?.click()} disabled={occupe}>
              {occupe ? "Lecture…" : "Choisir un fichier"}
            </ModuleButton>
            <input
              ref={champ}
              type="file"
              accept=".xlsx,.csv"
              className="hidden"
              onChange={(e) => {
                void charger(e.target.files?.[0]);
                e.target.value = "";
              }}
            />
          </div>
          {erreur ? (
            <p role="alert" className="rounded-xl border border-red-200 bg-red-50 p-3 text-sm font-semibold text-red-800">
              {erreur}
            </p>
          ) : null}
        </ModuleCard>

        {liste ? (
          <ModuleCard bodyClassName="flex flex-col gap-4 p-5 sm:p-6">
            {surchargees.length > 0 ? (
              <div role="alert" className="rounded-xl border-2 border-red-500 bg-red-50 p-4 text-sm text-red-900">
                <p className="font-bold">
                  Attention : un bac n’a que {CAPACITE} encoches. Ces élèves ne figurent sur aucun masque.
                </p>
                <ul className="mt-2 flex flex-col gap-1">
                  {surchargees.map((c) => (
                    <li key={c.nom}>
                      <strong>
                        {c.nom} ({c.eleves.length} élèves) :
                      </strong>{" "}
                      {c.eleves
                        .slice(CAPACITE)
                        .map((e) => `${e.nom} ${e.prenom}`)
                        .join(", ")}
                    </li>
                  ))}
                </ul>
                <p className="mt-2">
                  Pour un second bac, donnez-leur dans le fichier un autre nom de classe (par exemple « 3A bis »).
                </p>
              </div>
            ) : null}

            {liste.avertissements.length > 0 || retouches.length > 0 ? (
              <ul className="flex flex-col gap-1 rounded-xl border border-amber-300 bg-amber-50 p-4 text-sm text-amber-900">
                {liste.avertissements.map((a) => (
                  <li key={a}>{a}</li>
                ))}
                {retouches.map((r, i) => (
                  <li key={`${r.classe}-${i}`}>
                    Classe {r.classe} : {r.eleve} —{" "}
                    {r.raccourcie
                      ? "nom trop long, coupé sur le masque (…)."
                      : r.simplifiee
                        ? "certains signes ne s’impriment pas (lettre sans accent, ou « ? ») : à vérifier."
                        : "nom long, imprimé sur deux lignes."}
                  </li>
                ))}
              </ul>
            ) : null}

            <table className={`w-full text-sm ${dash.ink}`}>
              <thead>
                <tr className="border-b border-slate-200 text-left">
                  <th className="py-2">Classe</th>
                  <th className="py-2">Élèves</th>
                  <th className="py-2">Encoches vides</th>
                </tr>
              </thead>
              <tbody>
                {liste.classes.map((c) => (
                  <tr key={c.nom} className="border-b border-slate-100">
                    <td className="py-2 font-semibold">{c.nom}</td>
                    <td className={`py-2 ${c.eleves.length > CAPACITE ? "font-bold text-red-700" : ""}`}>
                      {c.eleves.length}
                    </td>
                    <td className="py-2">{Math.max(0, CAPACITE - c.eleves.length)}</td>
                  </tr>
                ))}
              </tbody>
            </table>

            <div className="flex flex-wrap gap-3">
              <ModuleButton onClick={() => void telecharger()}>
                Télécharger le PDF ({liste.classes.length * 2} pages)
              </ModuleButton>
              <ModuleButton variant="secondary" onClick={effacer}>
                Effacer la liste
              </ModuleButton>
            </div>
          </ModuleCard>
        ) : null}

        <ModuleCard bodyClassName="p-5 sm:p-6">
          <h2 className={`text-base font-semibold ${dash.ink}`}>Mode d’emploi</h2>
          <ol className={`mt-3 flex list-decimal flex-col gap-2 pl-5 text-sm ${dash.textMid}`}>
            <li>
              Préparez un fichier avec les colonnes <strong>Classe</strong>, <strong>Nom</strong> et{" "}
              <strong>Prénom</strong> (un élève par ligne, dans un seul onglet).
            </li>
            <li>Déposez-le ci-dessus, lisez les alertes, puis téléchargez le PDF.</li>
            <li>
              Imprimez sur carton ou papier épais, en A4 portrait, en <strong>taille réelle (100 %)</strong> : jamais
              « Ajuster à la page ». Recto seul.
            </li>
            <li>
              Avant d’imprimer toutes les classes, faites un essai sur une classe : le trait en bas de page doit mesurer{" "}
              <strong>10 cm</strong> et la zone en pointillés <strong>18 × 26 cm</strong>. Posez l’essai sur un bac.
            </li>
            <li>
              Découpez le contour en pointillés, puis évidez au cutter les rectangles en pointillés (ceux qui ont un
              nom). Les rectangles gris sans nom restent fermés.
            </li>
            <li>
              Posez les deux feuilles côte à côte sur le bac : « gauche » (1/2) à gauche, « droite » (2/2) à droite.
              La classe et le côté restent écrits en haut de chaque feuille après la découpe.
            </li>
            <li>
              Les noms sont classés par ordre alphabétique, colonne par colonne, de haut en bas. Chaque nom est écrit
              au-dessus de son encoche.
            </li>
          </ol>
        </ModuleCard>
      </div>
    </ModulePageShell>
  );
}
