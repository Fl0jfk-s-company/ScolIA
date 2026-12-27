-- 7413 — Socle 42, lot V8-b : honorabilité des accompagnateurs non personnels de l'Éducation nationale (FIJAIS ; VOY-153, CV-28,
-- conception 42 §5.6, §10, §16, §21.3). ScolIA ne fait que PRÉPARER la liste que la direction transmet à la DSDEN :
--   * le RÉSULTAT du contrôle n'est JAMAIS stocké ; seules les cases « contrôle demandé le » et « avis reçu le » (date et auteur) le sont ;
--   * l'état civil complémentaire (sexe, nom de naissance, premier prénom, date et lieu de naissance), saisi avec l'accord de la
--     personne, vit dans une table dédiée, minimale, EFFACÉE à la saisie de « avis reçu » (ou à la clôture / fin d'année) ;
--   * l'effacement laisse une trace en ajout seul, sans nom ; la dérogation de la direction est en ajout seul.
-- Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_fijais_reglage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Défaut prudent (absence de ligne) : exigé pour tout voyage avec nuitée, public comme privé (Q-V39).
    exige BOOLEAN NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_fijais_reglage_uq UNIQUE (etablissement_id)
);

CREATE TABLE IF NOT EXISTS ent_sortie_fijais_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    etat TEXT NOT NULL CHECK (etat IN ('a_demander', 'accord_recueilli', 'liste_transmise', 'avis_recu', 'exempte')),
    accord_le DATE,
    accord_par_user_id UUID,
    transmise_le DATE,
    transmise_par_user_id UUID,
    avis_le DATE,
    avis_par_user_id UUID,
    -- Personnel de l'Éducation nationale reconnu par la direction (correction manuelle) : motif court, sans nom.
    motif_exemption TEXT CHECK (motif_exemption IS NULL OR length(btrim(motif_exemption)) BETWEEN 1 AND 200),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_fijais_suivi_uq UNIQUE (sortie_id, personne_id),
    CONSTRAINT ent_sortie_fijais_suivi_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_fijais_suivi_etat_chk CHECK (
        (etat <> 'a_demander' OR (accord_le IS NULL AND transmise_le IS NULL AND avis_le IS NULL))
        AND (etat <> 'accord_recueilli' OR (accord_le IS NOT NULL AND transmise_le IS NULL AND avis_le IS NULL))
        AND (etat <> 'liste_transmise' OR (accord_le IS NOT NULL AND transmise_le IS NOT NULL AND avis_le IS NULL))
        AND (etat <> 'avis_recu' OR (accord_le IS NOT NULL AND transmise_le IS NOT NULL AND avis_le IS NOT NULL))
        AND (etat <> 'exempte' OR (motif_exemption IS NOT NULL AND avis_le IS NULL))
        AND (etat = 'exempte' OR motif_exemption IS NULL)),
    CONSTRAINT ent_sortie_fijais_suivi_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id),
    CONSTRAINT ent_sortie_fijais_suivi_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES ent_personne (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_fijais_suivi_sortie_idx
    ON ent_sortie_fijais_suivi (etablissement_id, sortie_id);

-- État civil complémentaire : minimal, avec l'accord de la personne, détruit à « avis reçu ».
CREATE TABLE IF NOT EXISTS ent_sortie_fijais_etat_civil (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    suivi_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    sexe TEXT NOT NULL CHECK (sexe IN ('F', 'M')),
    nom_naissance TEXT NOT NULL CHECK (length(btrim(nom_naissance)) BETWEEN 1 AND 120),
    premier_prenom TEXT CHECK (premier_prenom IS NULL OR length(btrim(premier_prenom)) BETWEEN 1 AND 80),
    date_naissance DATE NOT NULL,
    lieu_naissance TEXT NOT NULL CHECK (length(btrim(lieu_naissance)) BETWEEN 1 AND 120),
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    saisi_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_fijais_etat_civil_uq UNIQUE (suivi_id),
    CONSTRAINT ent_sortie_fijais_etat_civil_suivi_fk FOREIGN KEY (etablissement_id, suivi_id)
        REFERENCES ent_sortie_fijais_suivi (etablissement_id, id) ON DELETE CASCADE
);

-- Trace d'effacement : ajout seul, jamais un nom ni une personne.
CREATE TABLE IF NOT EXISTS ent_sortie_fijais_effacement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    cause TEXT NOT NULL CHECK (cause IN ('avis_recu', 'accord_retire', 'exemption', 'retrait_encadrant', 'cloture', 'fin_annee')),
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 1),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- NULL = le passage quotidien.
    fait_par_user_id UUID,
    CONSTRAINT ent_sortie_fijais_effacement_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
DROP TRIGGER IF EXISTS ent_sortie_fijais_effacement_immuable ON ent_sortie_fijais_effacement;
CREATE TRIGGER ent_sortie_fijais_effacement_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_fijais_effacement
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

-- Décision de la direction d'avancer malgré l'absence de retour : dérogation motivée, ajout seul.
CREATE TABLE IF NOT EXISTS ent_sortie_fijais_derogation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_fijais_derogation_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_fijais_derogation_sortie_idx
    ON ent_sortie_fijais_derogation (etablissement_id, sortie_id);
DROP TRIGGER IF EXISTS ent_sortie_fijais_derogation_immuable ON ent_sortie_fijais_derogation;
CREATE TRIGGER ent_sortie_fijais_derogation_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_fijais_derogation
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY[
    'ent_sortie_fijais_reglage', 'ent_sortie_fijais_suivi', 'ent_sortie_fijais_etat_civil',
    'ent_sortie_fijais_effacement', 'ent_sortie_fijais_derogation'
]);
