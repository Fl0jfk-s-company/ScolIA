-- Socle 49 (paie), lot RH8, RHP-208 : formations obligatoires et recyclages, réglés par établissement.
-- Les attestations restent dans `ent_rh_habilitation` (3065) ; ici, ce que l'établissement exige et de qui.

CREATE TABLE IF NOT EXISTS public.ent_rh_formation_obligatoire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_habilitation TEXT NOT NULL CHECK (type_habilitation IN
        ('electrique', 'caces', 'sst', 'incendie', 'hygiene_alimentaire', 'travail_en_hauteur', 'produits_chimiques', 'autre')),
    -- Sans fonction : tous les salariés sous contrat.
    fonction_id UUID REFERENCES public.ent_fonction (id) ON DELETE RESTRICT,
    recyclage_mois INT CHECK (recyclage_mois IS NULL OR recyclage_mois BETWEEN 1 AND 120),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_formation_obligatoire_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_formation_obligatoire_uq ON public.ent_rh_formation_obligatoire
    (etablissement_id, type_habilitation, COALESCE(fonction_id, '00000000-0000-0000-0000-000000000000'::uuid));

SELECT public.ent_rh_journal_autoriser('formation_obligatoire_definie,formation_obligatoire_retiree');

SELECT ent_rls_poser(ARRAY['ent_rh_formation_obligatoire']);
