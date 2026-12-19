-- 738 — Socle 42, lot V14a : inscription des familles à une sortie à places limitées (conception 42 §9.1, VOY-141, VOY-144, CV-19, CV-20).
-- L'organisateur ouvre l'inscription (critère de classement : date ou critère pédagogique déclaré) ; les familles candidatent pour leur
-- enfant ; l'organisateur ferme les candidatures puis attribue les places (par date, par classement pédagogique, ou par tirage au
-- sort proposé, rejouable : la graine et l'ordre sont conservés, jamais fait par l'IA). Les candidats retenus deviennent participants,
-- les autres passent en liste d'attente ordonnée. Rien n'est envoyé aux familles (R-SV3). Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_inscription (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    critere TEXT NOT NULL CHECK (critere IN ('date', 'pedagogique')),
    critere_libelle TEXT CHECK (critere_libelle IS NULL OR length(critere_libelle) <= 500),
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouverte_par_user_id UUID NOT NULL,
    ferme_le TIMESTAMPTZ,
    attribuee_le TIMESTAMPTZ,
    attribuee_par_user_id UUID,
    attribuee_mode TEXT CHECK (attribuee_mode IS NULL OR attribuee_mode IN ('date', 'pedagogique', 'tirage')),
    tirage_id UUID,
    CONSTRAINT ent_sortie_inscription_uq UNIQUE (etablissement_id, sortie_id),
    CONSTRAINT ent_sortie_inscription_critere_ck CHECK (critere <> 'pedagogique' OR length(btrim(coalesce(critere_libelle, ''))) >= 1),
    CONSTRAINT ent_sortie_inscription_attrib_ck CHECK ((attribuee_le IS NULL) = (attribuee_mode IS NULL)),
    CONSTRAINT ent_sortie_inscription_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_sortie_candidature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    candidate_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    candidate_par_user_id UUID NOT NULL,
    rang_pedagogique INTEGER CHECK (rang_pedagogique IS NULL OR rang_pedagogique > 0),
    statut TEXT NOT NULL DEFAULT 'en_attente' CHECK (statut IN ('en_attente', 'retenue', 'liste_attente', 'retiree')),
    CONSTRAINT ent_sortie_candidature_uq UNIQUE (etablissement_id, sortie_id, eleve_id),
    CONSTRAINT ent_sortie_candidature_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id),
    CONSTRAINT ent_sortie_candidature_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_candidature_sortie_idx ON ent_sortie_candidature (etablissement_id, sortie_id, statut);

-- Un tirage au sort : la graine et l'ordre obtenu (identifiants d'élèves, jamais de nom) sont conservés ; rejouable à volonté.
CREATE TABLE IF NOT EXISTS ent_sortie_tirage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    graine TEXT NOT NULL CHECK (length(graine) BETWEEN 8 AND 100),
    nb_candidats INTEGER NOT NULL CHECK (nb_candidats >= 0),
    ordre JSONB NOT NULL,
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_tirage_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

DROP TRIGGER IF EXISTS ent_sortie_tirage_immuable ON ent_sortie_tirage;
CREATE TRIGGER ent_sortie_tirage_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_tirage
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_inscription', 'ent_sortie_candidature', 'ent_sortie_tirage']);
