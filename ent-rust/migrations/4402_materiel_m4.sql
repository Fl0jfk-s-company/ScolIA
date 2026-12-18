-- 4402 — Socle 44, lot M4 : inventaire par pointage (conception 44 §4.9, R-M4, R-M10). Un inventaire est une campagne de pointage ;
-- un seul est ouvert à la fois par établissement ; les pointages sont en ajout seul ; la clôture ne change l'état d'aucun
-- bien (un objet « non retrouvé » devient `perdu` par un geste explicite, jamais en silence). L'import du tableur et les
-- étiquettes n'ont pas de table propre. Aucune donnée de personne en dehors de l'auteur du geste. Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_inventaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    statut TEXT NOT NULL DEFAULT 'ouvert' CHECK (statut IN ('ouvert', 'clos')),
    ouvert_par_user_id UUID NOT NULL,
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    clos_par_user_id UUID,
    clos_le TIMESTAMPTZ,
    CONSTRAINT ent_materiel_inventaire_clos_chk CHECK ((statut = 'clos') = (clos_le IS NOT NULL AND clos_par_user_id IS NOT NULL)),
    CONSTRAINT ent_materiel_inventaire_id_uq UNIQUE (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_materiel_inventaire_ouvert_uq
    ON public.ent_materiel_inventaire (etablissement_id) WHERE statut = 'ouvert';

CREATE TABLE IF NOT EXISTS public.ent_materiel_pointage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    inventaire_id UUID NOT NULL,
    bien_id UUID NOT NULL,
    pointe_par_user_id UUID NOT NULL,
    pointe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_pointage_uq UNIQUE (inventaire_id, bien_id),
    CONSTRAINT ent_materiel_pointage_inventaire_fk FOREIGN KEY (etablissement_id, inventaire_id)
        REFERENCES public.ent_materiel_inventaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_pointage_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_pointage_inventaire_idx
    ON public.ent_materiel_pointage (etablissement_id, inventaire_id);
DROP TRIGGER IF EXISTS ent_materiel_pointage_immuable ON public.ent_materiel_pointage;
CREATE TRIGGER ent_materiel_pointage_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_pointage
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

-- Le journal du bien trace l'import et l'inventaire (actions ajoutées ; la contrainte de 4400 est remplacée).
ALTER TABLE public.ent_materiel_journal DROP CONSTRAINT IF EXISTS ent_materiel_journal_action_check;
ALTER TABLE public.ent_materiel_journal ADD CONSTRAINT ent_materiel_journal_action_check
    CHECK (action IN ('cree', 'prete', 'rendu', 'etat_change', 'importe', 'pointe'));

SELECT ent_rls_poser(ARRAY['ent_materiel_inventaire', 'ent_materiel_pointage']);
