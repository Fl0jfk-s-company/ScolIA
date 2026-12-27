-- 7492 — Socle 44, lot RM9 : entretien préventif récurrent. Un plan crée, à l'approche de l'échéance, une demande
-- d'intervention ordinaire (4400) ; une seule par échéance, et aucune tant que la précédente n'est pas traitée.
-- Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_conventions_preventif (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    bien_id UUID,
    lieu_libelle TEXT CHECK (lieu_libelle IS NULL OR char_length(lieu_libelle) <= 120),
    periodicite_jours INTEGER NOT NULL CHECK (periodicite_jours BETWEEN 1 AND 3650),
    prochaine_le DATE NOT NULL,
    responsable_user_id UUID,
    consigne TEXT CHECK (consigne IS NULL OR char_length(consigne) <= 600),
    actif BOOLEAN NOT NULL DEFAULT true,
    version INTEGER NOT NULL DEFAULT 1,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_conventions_preventif_cible_chk CHECK (bien_id IS NOT NULL OR lieu_libelle IS NOT NULL),
    CONSTRAINT ent_materiel_conventions_preventif_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_materiel_conventions_preventif_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_conventions_preventif_passage (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    preventif_id UUID NOT NULL,
    echeance DATE NOT NULL,
    intervention_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, preventif_id, echeance),
    CONSTRAINT ent_materiel_conventions_passage_plan_fk FOREIGN KEY (etablissement_id, preventif_id)
        REFERENCES public.ent_materiel_conventions_preventif (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_conventions_passage_intervention_fk FOREIGN KEY (etablissement_id, intervention_id)
        REFERENCES public.ent_materiel_intervention (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_materiel_conventions_preventif', 'ent_materiel_conventions_preventif_passage']);
