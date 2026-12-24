-- 2550 — Socle 27, lot G7 : lots d'élimination (RGP-261 à RGP-270 ; §8.4, §17.2 ; R-RG1, R-RG6, R-RG7, R-RG40).
-- Migration additive, sans JSON ni tableau. Les lots ne portent que des identifiants d'objets racines.
--
-- Cycle : propose → en_relecture (échantillon ouvert) → [a_viser →] valide / vise → en_execution → execute (G8),
-- ou annule. Aucun lot ne s'exécute sans validation (deux personnes distinctes pour des dossiers d'élèves
-- détruits) ni, si la règle l'exige, sans visa (R-RG6) : ces gardes sont aussi posées EN BASE.
-- Numéro 2550 : celui que la conception réserve à G7, hors de l'ordre de pose des migrations versées.

CREATE TABLE IF NOT EXISTS cons_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie_code TEXT NOT NULL CHECK (categorie_code ~ '^[a-z]{2,8}\.[a-z_]{2,40}$'),
    -- Règle appliquée au moment de la proposition (R-RG39 : jamais réécrite).
    regle_version INTEGER NOT NULL CHECK (regle_version >= 1),
    sort_final TEXT NOT NULL CHECK (sort_final IN ('destruction', 'tri', 'conservation_definitive')),
    visa_exige BOOLEAN NOT NULL,
    -- Deux personnes distinctes pour détruire des dossiers d'élèves (R-RG7).
    validations_requises SMALLINT NOT NULL CHECK (validations_requises IN (1, 2)),
    etat TEXT NOT NULL DEFAULT 'propose' CHECK (etat IN (
        'propose', 'en_relecture', 'a_viser', 'valide', 'vise', 'en_execution', 'execute', 'annule')),
    graine_echantillon BIGINT NOT NULL,
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- NULL : proposé par le système.
    propose_par_compte_id UUID REFERENCES ent_user (id),
    jour_de_reference DATE NOT NULL,
    execute_le TIMESTAMPTZ,
    annule_le TIMESTAMPTZ,
    annule_par_compte_id UUID REFERENCES ent_user (id),
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(btrim(annule_motif)) BETWEEN 3 AND 500),
    certificat_document_id UUID,
    bordereau_document_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_lot_id_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cons_lot_annulation_coherente CHECK (
        (etat = 'annule') = (annule_le IS NOT NULL)
        AND (annule_le IS NULL) = (annule_par_compte_id IS NULL)
        AND (annule_le IS NULL) = (annule_motif IS NULL)),
    CONSTRAINT cons_lot_execution_datee CHECK ((etat = 'execute') = (execute_le IS NOT NULL))
);
-- Un seul lot ouvert par catégorie : deux lots ne se disputent pas les mêmes objets.
CREATE UNIQUE INDEX IF NOT EXISTS cons_lot_un_ouvert_uq
    ON cons_lot (etablissement_id, categorie_code) WHERE etat NOT IN ('execute', 'annule');
CREATE INDEX IF NOT EXISTS cons_lot_etat_idx ON cons_lot (etablissement_id, etat, propose_le DESC);

CREATE TABLE IF NOT EXISTS cons_lot_objet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    retire_motif TEXT CHECK (retire_motif IS NULL OR length(btrim(retire_motif)) BETWEEN 3 AND 500),
    retire_par_compte_id UUID REFERENCES ent_user (id),
    retire_le TIMESTAMPTZ,
    -- Renseignés par l'exécution (G8).
    resultat TEXT CHECK (resultat IS NULL OR resultat IN ('detruit', 'anonymise', 'verse', 'refuse')),
    resultat_raison TEXT CHECK (resultat_raison IS NULL OR resultat_raison ~ '^[a-z_]{2,40}$'),
    traite_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_lot_objet_uq UNIQUE (etablissement_id, lot_id, objet_type, objet_id),
    CONSTRAINT cons_lot_objet_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES cons_lot (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cons_lot_objet_retrait_coherent CHECK (
        (retire_le IS NULL) = (retire_motif IS NULL) AND (retire_le IS NULL) = (retire_par_compte_id IS NULL))
);
CREATE INDEX IF NOT EXISTS cons_lot_objet_lot_idx ON cons_lot_objet (etablissement_id, lot_id);

CREATE TABLE IF NOT EXISTS cons_lot_validation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    par_personne_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Deux comptes d'une même personne ne comptent pas pour deux (R-RG7).
    CONSTRAINT cons_lot_validation_personne_uq UNIQUE (etablissement_id, lot_id, par_personne_id),
    CONSTRAINT cons_lot_validation_compte_uq UNIQUE (etablissement_id, lot_id, par_compte_id),
    CONSTRAINT cons_lot_validation_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES cons_lot (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS cons_visa (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    reference TEXT NOT NULL CHECK (length(btrim(reference)) BETWEEN 2 AND 120),
    date_visa DATE NOT NULL,
    service TEXT NOT NULL CHECK (length(btrim(service)) BETWEEN 2 AND 200),
    -- R-RG6 : référence ET pièce jointe.
    piece_document_id UUID NOT NULL,
    saisi_par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_visa_un_par_lot_uq UNIQUE (etablissement_id, lot_id),
    CONSTRAINT cons_visa_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES cons_lot (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS cons_lot_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    evenement TEXT NOT NULL CHECK (evenement IN (
        'propose', 'echantillon_ouvert', 'objet_retire', 'valide', 'visa_saisi', 'annule')),
    par_compte_id UUID,
    par_role TEXT CHECK (par_role IS NULL OR length(par_role) <= 60),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_lot_journal_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES cons_lot (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cons_lot_journal_lot_idx ON cons_lot_journal (etablissement_id, lot_id, le);

CREATE OR REPLACE FUNCTION cons_lot_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'cons_lot_journal est en ajout seul (% interdit)', TG_OP USING ERRCODE = '42501';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
CREATE OR REPLACE TRIGGER cons_lot_journal_ajout_seul_trg
    BEFORE UPDATE OR DELETE ON cons_lot_journal FOR EACH ROW EXECUTE FUNCTION cons_lot_journal_ajout_seul();
CREATE OR REPLACE TRIGGER cons_lot_journal_sans_truncate_trg
    BEFORE TRUNCATE ON cons_lot_journal FOR EACH STATEMENT EXECUTE FUNCTION cons_lot_journal_ajout_seul();

-- Gardes en base : un lot ne passe en exécution que validé (le nombre de personnes distinctes requis) et, si la
-- règle l'exige, visé (R-RG6, R-RG7). Même si une application oubliait de le vérifier.
CREATE OR REPLACE FUNCTION cons_lot_garde() RETURNS trigger AS $$
DECLARE
    nb_validations INTEGER;
    a_visa BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cons_lot : un lot ne se supprime pas (preuve)' USING ERRCODE = '42501';
    END IF;
    IF NEW.categorie_code IS DISTINCT FROM OLD.categorie_code
       OR NEW.sort_final IS DISTINCT FROM OLD.sort_final
       OR NEW.regle_version IS DISTINCT FROM OLD.regle_version
       OR NEW.visa_exige IS DISTINCT FROM OLD.visa_exige
       OR NEW.validations_requises IS DISTINCT FROM OLD.validations_requises
       OR NEW.graine_echantillon IS DISTINCT FROM OLD.graine_echantillon THEN
        RAISE EXCEPTION 'cons_lot : catégorie, règle, sort et graine d''un lot sont figés' USING ERRCODE = '42501';
    END IF;
    IF OLD.etat IN ('execute', 'annule') AND NEW.etat IS DISTINCT FROM OLD.etat THEN
        RAISE EXCEPTION 'cons_lot : un lot % ne change plus d''état', OLD.etat USING ERRCODE = '42501';
    END IF;
    IF NEW.etat IN ('a_viser', 'valide', 'vise', 'en_execution', 'execute') AND NEW.etat IS DISTINCT FROM OLD.etat THEN
        SELECT count(*) INTO nb_validations FROM public.cons_lot_validation v
         WHERE v.etablissement_id = NEW.etablissement_id AND v.lot_id = NEW.id;
        IF nb_validations < NEW.validations_requises THEN
            RAISE EXCEPTION 'cons_lot : validation insuffisante (% sur %)', nb_validations, NEW.validations_requises
                USING ERRCODE = '42501';
        END IF;
        IF NEW.visa_exige AND NEW.etat IN ('en_execution', 'execute') THEN
            SELECT EXISTS (SELECT 1 FROM public.cons_visa v
                            WHERE v.etablissement_id = NEW.etablissement_id AND v.lot_id = NEW.id) INTO a_visa;
            IF NOT a_visa THEN
                RAISE EXCEPTION 'cons_lot : lot soumis à visa sans visa (R-RG6)' USING ERRCODE = '42501';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
CREATE OR REPLACE TRIGGER cons_lot_garde_trg
    BEFORE UPDATE OR DELETE ON cons_lot FOR EACH ROW EXECUTE FUNCTION cons_lot_garde();

SELECT ent_rls_poser(ARRAY['cons_lot', 'cons_lot_objet', 'cons_lot_validation', 'cons_visa', 'cons_lot_journal']);
