-- Socle 15, lot A7 (R-AP53) : plafond annuel par nature d'absence (enfant malade, congés exceptionnels…).
-- Dépasser un plafond ne bloque rien : la décision reste à prendre.
CREATE TABLE IF NOT EXISTS ent_absp_compteur_regle (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature_id UUID NOT NULL REFERENCES ent_absp_nature (id),
    plafond_jours NUMERIC(5, 1) NOT NULL CHECK (plafond_jours > 0 AND plafond_jours <= 366),
    periode TEXT NOT NULL CHECK (periode IN ('annee_scolaire', 'annee_civile', 'glissante_12_mois')),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, nature_id)
);

SELECT public.ent_rls_poser(ARRAY['ent_absp_compteur_regle']);
