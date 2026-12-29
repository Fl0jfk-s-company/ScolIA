-- Socle 39 (stages), lot ST1 (fin) : offres et candidatures (STG-140 à 149), avenants (STG-220 à 224), accueil
-- dans l'établissement de l'élève resté sans lieu (STG-159). Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_stage_offre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entreprise_id UUID,
    organisme_propose TEXT CHECK (organisme_propose IS NULL OR length(organisme_propose) <= 200),
    commune TEXT CHECK (commune IS NULL OR length(commune) <= 120),
    intitule TEXT NOT NULL CHECK (length(intitule) BETWEEN 1 AND 160),
    description TEXT CHECK (description IS NULL OR length(description) <= 2000),
    conditions TEXT CHECK (conditions IS NULL OR length(conditions) <= 500),
    dispositif_code TEXT REFERENCES ref_stage_dispositif (code),
    places SMALLINT NOT NULL DEFAULT 1 CHECK (places BETWEEN 1 AND 100),
    du DATE,
    au DATE,
    etat TEXT NOT NULL DEFAULT 'proposee' CHECK (etat IN ('proposee', 'publiee', 'pourvue', 'close', 'refusee')),
    motif TEXT CHECK (motif IS NULL OR length(motif) <= 300),
    deposee_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_offre_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_offre_dates_chk CHECK ((du IS NULL) = (au IS NULL) AND (du IS NULL OR au >= du)),
    CONSTRAINT ent_stage_offre_organisme_chk CHECK (entreprise_id IS NOT NULL OR organisme_propose IS NOT NULL),
    CONSTRAINT ent_stage_offre_entreprise_fk FOREIGN KEY (etablissement_id, entreprise_id)
        REFERENCES ent_entreprise (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_offre_etat_idx ON ent_stage_offre (etablissement_id, etat);

CREATE TABLE IF NOT EXISTS ent_stage_candidature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    offre_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    message TEXT CHECK (message IS NULL OR length(message) <= 1000),
    etat TEXT NOT NULL DEFAULT 'envoyee'
        CHECK (etat IN ('envoyee', 'vue', 'entretien', 'acceptee', 'refusee', 'retiree')),
    stage_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_candidature_offre_fk FOREIGN KEY (etablissement_id, offre_id)
        REFERENCES ent_stage_offre (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_candidature_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_candidature_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_candidature_active_uq
    ON ent_stage_candidature (etablissement_id, offre_id, eleve_id) WHERE etat <> 'retiree';

CREATE TABLE IF NOT EXISTS ent_stage_avenant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('etablissement', 'famille', 'eleve', 'tuteur')),
    nouveau_du DATE,
    nouveau_au DATE,
    nouveau_tuteur_contact_id UUID,
    motif TEXT NOT NULL CHECK (length(motif) BETWEEN 1 AND 500),
    etat TEXT NOT NULL DEFAULT 'demande' CHECK (etat IN ('demande', 'refuse', 'a_signer', 'applique', 'annule')),
    reponse TEXT CHECK (reponse IS NULL OR length(reponse) <= 300),
    decide_par_user_id UUID,
    signe_le DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_avenant_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_avenant_tuteur_fk FOREIGN KEY (etablissement_id, nouveau_tuteur_contact_id)
        REFERENCES ent_entreprise_contact (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_avenant_ouvert_uq
    ON ent_stage_avenant (etablissement_id, stage_id) WHERE etat IN ('demande', 'a_signer');

CREATE TABLE IF NOT EXISTS ent_stage_accueil_interne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('classe', 'permanence', 'travail')),
    classe_id UUID,
    consigne TEXT CHECK (consigne IS NULL OR length(consigne) <= 500),
    cree_par_user_id UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_accueil_dates_chk CHECK (au >= du AND au - du <= 100),
    CONSTRAINT ent_stage_accueil_classe_chk CHECK ((mode = 'classe') = (classe_id IS NOT NULL)),
    CONSTRAINT ent_stage_accueil_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_accueil_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES ent_classe (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_accueil_eleve_idx ON ent_stage_accueil_interne (etablissement_id, eleve_id, du);

-- Relances automatiques des familles : décochables par établissement.
ALTER TABLE ent_stage_parametre ADD COLUMN IF NOT EXISTS relance_auto BOOLEAN NOT NULL DEFAULT true;

SELECT ent_rls_poser(ARRAY['ent_stage_offre', 'ent_stage_candidature', 'ent_stage_avenant', 'ent_stage_accueil_interne']);

-- Reprise : un stage déclaré repris en dossier puis annulé ou rompu ne compte plus comme stage à l'appel.
CREATE OR REPLACE FUNCTION ent_eleve_en_stage(p_etab UUID, p_eleve UUID, p_jour DATE)
RETURNS BOOLEAN LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_convention_stage v
                    WHERE v.etablissement_id = p_etab AND v.eleve_id = p_eleve AND v.statut = 'declaree'
                      AND v.debut <= p_jour AND v.fin >= p_jour
                      AND NOT EXISTS (SELECT 1 FROM public.ent_stage r
                                       WHERE r.etablissement_id = p_etab AND r.id = v.id
                                         AND r.etat IN ('annule', 'rompu')))
        OR EXISTS (SELECT 1 FROM public.ent_stage st
                    WHERE st.etablissement_id = p_etab AND st.eleve_id = p_eleve
                      AND st.du <= p_jour AND st.au >= p_jour
                      AND public.ent_stage_jour_hors_lycee(p_etab, st.id, p_jour))
$$;
