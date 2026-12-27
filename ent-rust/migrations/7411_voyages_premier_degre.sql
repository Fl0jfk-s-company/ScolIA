-- 7411 — Socle 42, lot V8a (suite) : premier degré (taux d'encadrement, délais d'autorisation, suivi de l'IEN) et note d'organisation
-- transmise à la DSDEN (conception 42 §5.3, §5.6, §8.2, §8.3 ; R-SV3, R-SV4). Additive et rejouable.
--  * un réglage d'établissement (cases : chaque règle bloquante peut être rendue avertissement ; application automatique, forcée ou écartée) ;
--  * un petit fait par sortie (sortie école-collège du cycle 3 : taux de l'élémentaire) ;
--  * le suivi de l'IEN : dépôt du dossier, réponse (ajout seul, saisi par la direction) ;
--  * la trace « note d'organisation transmise à la DSDEN le … » (ajout seul, geste humain). La note elle-même n'est jamais conservée.
-- Aucune donnée d'élève, aucun JSON, aucun tableau en table. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_premier_degre_reglage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- auto : lu sur le profil d'établissement (degrés) ; oui / non : correction manuelle.
    application TEXT NOT NULL DEFAULT 'auto' CHECK (application IN ('auto', 'oui', 'non')),
    taux_bloquant BOOLEAN NOT NULL DEFAULT true,
    delai_bloquant BOOLEAN NOT NULL DEFAULT true,
    ien_reponse_bloquante BOOLEAN NOT NULL DEFAULT true,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_premier_degre_reglage_uq UNIQUE (etablissement_id)
);

CREATE TABLE IF NOT EXISTS ent_sortie_premier_degre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    ecole_college_cycle3 BOOLEAN NOT NULL DEFAULT false,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_premier_degre_uq UNIQUE (sortie_id),
    CONSTRAINT ent_sortie_premier_degre_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_sortie_ien_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    evenement TEXT NOT NULL CHECK (evenement IN ('depose', 'reponse_favorable', 'reponse_defavorable')),
    le DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 60),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_ien_suivi_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_ien_suivi_sortie_idx
    ON ent_sortie_ien_suivi (etablissement_id, sortie_id, cree_le DESC);

DROP TRIGGER IF EXISTS ent_sortie_ien_suivi_immuable ON ent_sortie_ien_suivi;
CREATE TRIGGER ent_sortie_ien_suivi_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_ien_suivi
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

CREATE TABLE IF NOT EXISTS ent_sortie_dsden_transmission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    transmise_le DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 60),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_dsden_transmission_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_dsden_transmission_sortie_idx
    ON ent_sortie_dsden_transmission (etablissement_id, sortie_id, cree_le DESC);

DROP TRIGGER IF EXISTS ent_sortie_dsden_transmission_immuable ON ent_sortie_dsden_transmission;
CREATE TRIGGER ent_sortie_dsden_transmission_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_dsden_transmission
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY[
    'ent_sortie_premier_degre_reglage', 'ent_sortie_premier_degre', 'ent_sortie_ien_suivi', 'ent_sortie_dsden_transmission']);
