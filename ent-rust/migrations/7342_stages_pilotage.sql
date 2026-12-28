-- 7342 — Socle 39, lot ST11 : journal de recherche de l'élève (STG-157), relance des organismes (STG-144) et trace
-- des exports (STG-300). Additive, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS public.ent_stage_demarche (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    entreprise TEXT NOT NULL CHECK (char_length(btrim(entreprise)) BETWEEN 1 AND 200),
    contactee_le DATE NOT NULL,
    moyen TEXT NOT NULL CHECK (moyen IN ('courriel', 'telephone', 'visite', 'courrier', 'autre')),
    resultat TEXT NOT NULL CHECK (resultat IN ('en_attente', 'entretien', 'acceptee', 'refusee', 'sans_reponse')),
    note TEXT CHECK (note IS NULL OR char_length(note) <= 500),
    auteur TEXT NOT NULL CHECK (auteur IN ('eleve', 'responsable', 'equipe')),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_demarche_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_demarche_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_demarche_eleve_idx
    ON public.ent_stage_demarche (etablissement_id, eleve_id, contactee_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_stage_sollicitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entreprise_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    envoyee_le DATE NOT NULL,
    envoyee_par UUID NOT NULL,
    courriel_envoye BOOLEAN NOT NULL DEFAULT false,
    reponse TEXT CHECK (reponse IS NULL OR reponse IN ('oui', 'non', 'peut_etre')),
    places SMALLINT CHECK (places IS NULL OR places BETWEEN 0 AND 200),
    note TEXT CHECK (note IS NULL OR char_length(note) <= 500),
    reponse_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_sollicitation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_sollicitation_entreprise_fk FOREIGN KEY (etablissement_id, entreprise_id)
        REFERENCES public.ent_entreprise (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_sollicitation_contact_fk FOREIGN KEY (etablissement_id, contact_id)
        REFERENCES public.ent_entreprise_contact (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_sollicitation_entreprise_idx
    ON public.ent_stage_sollicitation (etablissement_id, entreprise_id, envoyee_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_stage_export (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('pilotage')),
    lignes INTEGER NOT NULL CHECK (lignes >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_export_etab_id_uq UNIQUE (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_stage_demarche', 'ent_stage_sollicitation', 'ent_stage_export']);
