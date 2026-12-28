-- 7267 — Socle 27, L26 : exécution réelle des lots relus (RGP-261 à RGP-288) et versement aux archives (RGP-276 à RGP-282).
-- Additive et rejouable. Aucune donnée n'est touchée par la migration.

-- Dossiers d'un lot mis à part pour les archives, et contrôle du lendemain (RGP-286).
ALTER TABLE cons_lot_objet ADD COLUMN IF NOT EXISTS a_verser BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE cons_lot ADD COLUMN IF NOT EXISTS controle_le TIMESTAMPTZ;
ALTER TABLE cons_lot ADD COLUMN IF NOT EXISTS controle_restants INTEGER;
ALTER TABLE cons_lot ADD COLUMN IF NOT EXISTS critere_tri TEXT CHECK (critere_tri IS NULL OR length(critere_tri) <= 200);

-- Pièces jointes d'un visa, d'une réquisition ou d'un accusé de réception.
CREATE TABLE IF NOT EXISTS cons_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    usage TEXT NOT NULL CHECK (usage IN ('visa', 'requisition', 'accuse')),
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 200),
    mime TEXT NOT NULL CHECK (length(mime) <= 100),
    cle_objet TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    taille_octets BIGINT NOT NULL CHECK (taille_octets > 0),
    depose_par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_piece_id_etab_uq UNIQUE (etablissement_id, id)
);

-- Un versement : ce qui a été préparé, transmis, puis accepté par le service d'archives.
CREATE TABLE IF NOT EXISTS arc_versement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID,
    annee_id UUID,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 2 AND 200),
    service TEXT NOT NULL CHECK (length(btrim(service)) BETWEEN 2 AND 200),
    etat TEXT NOT NULL DEFAULT 'prepare' CHECK (etat IN ('prepare', 'transmis', 'accuse', 'annule')),
    format_version TEXT NOT NULL DEFAULT 'seda_2_2',
    objets INTEGER NOT NULL CHECK (objets > 0),
    paquet_cle_objet TEXT NOT NULL,
    paquet_sha256 TEXT NOT NULL,
    taille_octets BIGINT NOT NULL CHECK (taille_octets > 0),
    cree_par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    transmis_le DATE,
    accuse_reference TEXT CHECK (accuse_reference IS NULL OR length(btrim(accuse_reference)) BETWEEN 2 AND 120),
    accuse_le DATE,
    accuse_piece_id UUID,
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(btrim(annule_motif)) BETWEEN 3 AND 500),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT arc_versement_id_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT arc_versement_une_source CHECK ((lot_id IS NULL) <> (annee_id IS NULL)),
    CONSTRAINT arc_versement_accuse_coherent CHECK (
        (etat = 'accuse') = (accuse_reference IS NOT NULL) AND (accuse_reference IS NULL) = (accuse_le IS NULL)
        AND (etat NOT IN ('transmis', 'accuse') OR transmis_le IS NOT NULL)),
    CONSTRAINT arc_versement_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES cons_lot (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT arc_versement_piece_fk FOREIGN KEY (etablissement_id, accuse_piece_id)
        REFERENCES cons_piece (etablissement_id, id) ON DELETE RESTRICT
);
-- Un lot ou une année ne se verse qu'une fois à la fois.
CREATE UNIQUE INDEX IF NOT EXISTS arc_versement_lot_uq ON arc_versement (etablissement_id, lot_id)
    WHERE lot_id IS NOT NULL AND etat <> 'annule';
CREATE UNIQUE INDEX IF NOT EXISTS arc_versement_annee_uq ON arc_versement (etablissement_id, annee_id)
    WHERE annee_id IS NOT NULL AND etat <> 'annule';

CREATE TABLE IF NOT EXISTS arc_versement_objet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    versement_id UUID NOT NULL,
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT arc_versement_objet_uq UNIQUE (etablissement_id, versement_id, objet_type, objet_id),
    CONSTRAINT arc_versement_objet_fk FOREIGN KEY (etablissement_id, versement_id)
        REFERENCES arc_versement (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS arc_versement_objet_objet_idx ON arc_versement_objet (etablissement_id, objet_type, objet_id);

-- Une preuve ne se réécrit pas : un versement accepté ou annulé est figé, aucun ne se supprime.
CREATE OR REPLACE FUNCTION arc_versement_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'arc_versement : un versement ne se supprime pas (preuve)' USING ERRCODE = '42501';
    END IF;
    IF OLD.etat IN ('accuse', 'annule') OR NEW.paquet_sha256 IS DISTINCT FROM OLD.paquet_sha256
       OR NEW.paquet_cle_objet IS DISTINCT FROM OLD.paquet_cle_objet OR NEW.objets IS DISTINCT FROM OLD.objets THEN
        RAISE EXCEPTION 'arc_versement : versement figé' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END $$;
CREATE OR REPLACE TRIGGER arc_versement_garde_trg
    BEFORE UPDATE OR DELETE ON arc_versement FOR EACH ROW EXECUTE FUNCTION arc_versement_garde();

-- RGP-287 : fichiers à retirer du stockage, notés dans la transaction qui supprime leur fiche ; repris jusqu'à réussite.
CREATE TABLE IF NOT EXISTS cons_fichier_a_retirer (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cle_objet TEXT NOT NULL,
    demande_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS cons_fichier_a_retirer_idx ON cons_fichier_a_retirer (etablissement_id, demande_le)
    WHERE retire_le IS NULL;

SELECT ent_rls_poser(ARRAY['cons_piece', 'arc_versement', 'arc_versement_objet', 'cons_fichier_a_retirer']);

-- L'élimination d'un objet est-elle en cours dans cette transaction ? Vrai seulement si l'objet annoncé appartient à un lot
-- réellement en exécution (donc relu, validé et visé : `cons_lot_garde`), ou déjà exécuté (rejeu après restauration).
CREATE OR REPLACE FUNCTION public.ent_sort_final_en_cours(p_etab UUID) RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT COALESCE(current_setting('ent.sort_final_objet', true), '') <> ''
       AND EXISTS (SELECT 1 FROM public.cons_lot_objet o
                     JOIN public.cons_lot l ON l.etablissement_id = o.etablissement_id AND l.id = o.lot_id
                    WHERE o.etablissement_id = p_etab
                      AND o.objet_id = NULLIF(current_setting('ent.sort_final_objet', true), '')::uuid
                      AND o.retire_le IS NULL AND l.etat IN ('en_execution', 'execute'))
$$;

-- Les gardes « ajout seul » des seules tables que vide l'anonymisation d'un dossier : la même exception, posée en tête de leur
-- corps sans en changer le reste. Une garde réécrite plus tard sans elle fait échouer l'essai `l26_dossier_anonymise`.
DO $$
DECLARE
    f RECORD;
    corps TEXT;
    ajout CONSTANT TEXT := E'BEGIN\n    IF public.ent_sort_final_en_cours(OLD.etablissement_id) THEN\n        IF TG_OP = ''DELETE'' THEN RETURN OLD; END IF;\n        RETURN NEW;\n    END IF;';
BEGIN
    FOR f IN
        SELECT DISTINCT p.oid, p.proname
          FROM pg_trigger t
          JOIN pg_proc p ON p.oid = t.tgfoid
         WHERE NOT t.tgisinternal
           AND (t.tgtype::int & 3) = 3 AND (t.tgtype::int & 4) = 0      -- BEFORE, par ligne, sans INSERT
           AND t.tgrelid::regclass::text IN (
               'ent_eleve_capacite', 'ent_eleve_confidentialite', 'ent_eleve_coordonnee', 'ent_eleve_identifiant',
               'ent_eleve_identite', 'ent_eleve_identite_scellee', 'ent_eleve_lien_decision', 'ent_eleve_photo',
               'ent_eleve_photo_refus', 'ent_eleve_proposition', 'ent_eleve_proposition_champ', 'ent_eleve_statut_journal',
               'ent_bulletin', 'ent_stage_fait')
    LOOP
        corps := pg_get_functiondef(f.oid);
        CONTINUE WHEN position('ent_sort_final_en_cours' IN corps) > 0;
        corps := regexp_replace(corps, '\mBEGIN\M', ajout);
        IF position('ent_sort_final_en_cours' IN corps) = 0 THEN
            RAISE EXCEPTION '7267 : garde % introuvable', f.proname;
        END IF;
        EXECUTE corps;
    END LOOP;
END $$;

-- R-RG41 : le journal des modifications ne s'anonymise que sous un lot en exécution, et seulement son texte. Qui, quand et
-- quelle action restent ; tout autre changement et toute suppression restent refusés.
CREATE OR REPLACE FUNCTION ent_journal_modif_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND public.ent_sort_final_en_cours(OLD.etablissement_id)
       AND (to_jsonb(NEW) - 'libelle' - 'payload') = (to_jsonb(OLD) - 'libelle' - 'payload') THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'ent_journal_modif est en ajout seul (% interdit)', TG_OP
        USING ERRCODE = '42501';
END;
$$;
