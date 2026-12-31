-- Socle 51, lot PBA6 : ce que le centre dit à l'employeur et ce qu'il reçoit de lui (PBA-176, 179, 180, 181, 182).
-- Réglages (S-5104, S-5108, S-5115), absences imposées par le centre (exclusion, fermeture), attestation de l'employeur
-- pour une absence à sa demande, heures de formation à distance. Aucun motif de santé.

ALTER TABLE public.ent_opco_reglage
    ADD COLUMN IF NOT EXISTS informer_titulaires BOOLEAN NOT NULL DEFAULT true,
    ADD COLUMN IF NOT EXISTS motif_exclusion BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS heures_distance BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_info_employeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('exclusion', 'fermeture')),
    du DATE NOT NULL,
    au DATE NOT NULL,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 200),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_info_employeur_bornes_chk CHECK (au >= du),
    CONSTRAINT ent_apprentissage_info_employeur_uq UNIQUE (etablissement_id, contrat_id, nature, du),
    CONSTRAINT ent_apprentissage_info_employeur_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_attestation_employeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 500),
    recue_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    vue_le TIMESTAMPTZ,
    vue_par_user_id UUID,
    CONSTRAINT ent_apprentissage_attestation_bornes_chk CHECK (au >= du),
    CONSTRAINT ent_apprentissage_attestation_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_heures_distance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    jour DATE NOT NULL,
    minutes INTEGER NOT NULL CHECK (minutes BETWEEN 1 AND 720),
    preuve TEXT NOT NULL CHECK (char_length(btrim(preuve)) BETWEEN 1 AND 500),
    declare_par_user_id UUID NOT NULL,
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_heures_distance_uq UNIQUE (etablissement_id, contrat_id, jour, declare_par_user_id),
    CONSTRAINT ent_apprentissage_heures_distance_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_apprentissage_info_employeur', 'ent_apprentissage_attestation_employeur',
    'ent_apprentissage_heures_distance']);
