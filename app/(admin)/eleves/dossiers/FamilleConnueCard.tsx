"use client";

export type FamilleConnue = {
  foyerId: string;
  label: string;
  matchedEmails: string[];
  responsables: Array<{
    prenom: string;
    nom: string;
    email: string | null;
    telephone: string | null;
    emailEnCommun: boolean;
  }>;
  enfants: Array<{ id: string; prenom: string; nom: string; classe: string | null; status: string }>;
};

function enfantLabel(k: FamilleConnue["enfants"][number]): string {
  const base = `${k.prenom} ${k.nom.toUpperCase()}`;
  if (k.status === "preinscrit") return `${base} (préinscrit${k.classe ? ` ${k.classe}` : ""})`;
  if (k.status !== "inscrit") return `${base} (ancien élève)`;
  return k.classe ? `${base} (${k.classe})` : base;
}

/**
 * Formulaire « Créer un dossier » : famille déjà connue pour un e-mail saisi.
 * Le personnel confirme (« C'est cette famille ») : l'enfant rejoindra ce foyer à la création.
 */
export default function FamilleConnueCard(props: {
  familles: FamilleConnue[];
  choisie: FamilleConnue | null;
  onChoisir: (f: FamilleConnue) => void;
  onEcarter: (foyerId: string) => void;
  onAnnuler: () => void;
}) {
  const { familles, choisie, onChoisir, onEcarter, onAnnuler } = props;

  if (choisie) {
    return (
      <div className="mt-4 rounded-2xl border border-emerald-200 bg-emerald-50 p-4 text-sm text-emerald-900">
        <p className="font-bold">L’élève rejoindra la famille : {choisie.label}</p>
        {choisie.enfants.length ? (
          <p className="mt-1 text-xs">Fratrie : {choisie.enfants.map(enfantLabel).join(", ")}</p>
        ) : null}
        <p className="mt-1 text-xs">
          Les parents ci-dessus viennent du foyer. Le foyer n’est pas modifié : pour le changer, passez par
          « Foyers ».
        </p>
        <button
          type="button"
          onClick={onAnnuler}
          className="mt-2 text-xs font-semibold text-slate-600 underline hover:text-red-600"
        >
          Annuler : ce n’est pas cette famille
        </button>
      </div>
    );
  }

  if (!familles.length) return null;

  return (
    <div className="mt-4 space-y-3">
      {familles.map((f) => (
        <div key={f.foyerId} className="rounded-2xl border border-amber-200 bg-amber-50 p-4 text-sm text-amber-900">
          <p className="font-bold">Famille déjà connue : {f.label}</p>
          <p className="mt-1 text-xs">E-mail reconnu : {f.matchedEmails.join(", ")}</p>
          {f.enfants.length ? (
            <p className="mt-1 text-xs">Enfants chez nous : {f.enfants.map(enfantLabel).join(", ")}</p>
          ) : null}
          {f.responsables.length ? (
            <ul className="mt-1 list-disc pl-5 text-xs">
              {f.responsables.map((r, i) => (
                <li key={i}>
                  {r.prenom} {r.nom.toUpperCase()} — {r.email || "sans e-mail"}
                </li>
              ))}
            </ul>
          ) : null}
          <div className="mt-3 flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => onChoisir(f)}
              className="rounded-xl bg-amber-600 px-4 py-2 text-xs font-bold text-white hover:bg-amber-700"
            >
              C’est cette famille
            </button>
            <button
              type="button"
              onClick={() => onEcarter(f.foyerId)}
              className="rounded-xl border border-slate-300 bg-white px-4 py-2 text-xs font-bold text-slate-700"
            >
              Non, autre famille
            </button>
          </div>
        </div>
      ))}
    </div>
  );
}
