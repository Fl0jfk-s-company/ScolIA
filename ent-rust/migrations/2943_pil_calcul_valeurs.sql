-- 2943 — Socle 47 (pilotage), lot PI3 : calculs, valeurs de cellules et file « à recalculer » (`47_PILOTAGE.md` §24, §27.3). Ces tables sont
-- **reconstructibles** (recalculées après une restauration, E9) ; la lecture ne passe que par la porte unique `pilotage_valeur` (R-PI4,
-- test d'architecture). L'état de diffusion (publiable, masqué, sans objet, incomplet) est **stocké à l'écriture** et revérifié à la lecture.
-- Aucune colonne JSON ni tableau, aucun identifiant de personne. Additive et rejouable ; RLS posée dans la migration.

CREATE TABLE IF NOT EXISTS public.pil_calcul (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_version_id UUID NOT NULL REFERENCES public.ref_pil_indicateur_version (id),
    periode_id UUID NOT NULL,
    declencheur TEXT NOT NULL CHECK (declencheur IN ('nuit', 'evenement', 'demande', 'figement', 'restauration')),
    debut TIMESTAMPTZ NOT NULL DEFAULT now(),
    fin TIMESTAMPTZ,
    etat TEXT NOT NULL CHECK (etat IN ('en_cours', 'fait', 'echec', 'annule')),
    cause_echec TEXT CHECK (cause_echec IS NULL OR char_length(cause_echec) <= 300),
    CONSTRAINT pil_calcul_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_calcul_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.pil_periode (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS pil_calcul_idx ON public.pil_calcul (etablissement_id, indicateur_version_id, periode_id, debut);

CREATE TABLE IF NOT EXISTS public.pil_valeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    calcul_id UUID NOT NULL,
    indicateur_version_id UUID NOT NULL REFERENCES public.ref_pil_indicateur_version (id),
    periode_id UUID NOT NULL,
    modalite_1_id UUID,
    modalite_2_id UUID,
    numerateur NUMERIC(18,4) NOT NULL,
    denominateur NUMERIC(18,4),
    effectif_base INTEGER NOT NULL CHECK (effectif_base >= 0),
    effectif_complement INTEGER CHECK (effectif_complement IS NULL OR effectif_complement >= 0),
    diffusion TEXT NOT NULL CHECK (diffusion IN ('publiable', 'masque_primaire', 'masque_secondaire', 'sans_objet', 'incomplet')),
    fiabilite_pct SMALLINT CHECK (fiabilite_pct IS NULL OR fiabilite_pct BETWEEN 0 AND 100),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_valeur_calcul_fk FOREIGN KEY (etablissement_id, calcul_id)
        REFERENCES public.pil_calcul (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT pil_valeur_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.pil_periode (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT pil_valeur_modalite_1_fk FOREIGN KEY (etablissement_id, modalite_1_id)
        REFERENCES public.pil_modalite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT pil_valeur_modalite_2_fk FOREIGN KEY (etablissement_id, modalite_2_id)
        REFERENCES public.pil_modalite (etablissement_id, id) ON DELETE RESTRICT
);
-- Une cellule par indicateur, version, période et couple de modalités (l'absence de modalité compte comme une valeur).
CREATE UNIQUE INDEX IF NOT EXISTS pil_valeur_cellule_uq ON public.pil_valeur (
    etablissement_id, indicateur_version_id, periode_id,
    COALESCE(modalite_1_id, '00000000-0000-0000-0000-000000000000'::uuid),
    COALESCE(modalite_2_id, '00000000-0000-0000-0000-000000000000'::uuid));

CREATE TABLE IF NOT EXISTS public.pil_a_recalculer (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL REFERENCES public.ref_pil_indicateur (code),
    periode_id UUID NOT NULL,
    marque_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, indicateur_code, periode_id),
    CONSTRAINT pil_a_recalculer_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.pil_periode (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['pil_calcul', 'pil_valeur', 'pil_a_recalculer']);
