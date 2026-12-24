-- 2553 — Socle 27, lot G10 (partie établissement) : réquisitions d'autorité (RGP-293, CL27-25) et fin de contrat
-- (RGP-290 à RGP-292, §8.10, R-RG24). Migration additive, sans JSON ni tableau. Identifiants et dates seulement.
-- Non couvert ici (couche plateforme) : DPO consolidé multi-établissements, demandes éclatées, comptes inactifs.

CREATE TABLE IF NOT EXISTS cons_requisition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reference TEXT NOT NULL CHECK (length(btrim(reference)) BETWEEN 2 AND 120),
    autorite TEXT NOT NULL CHECK (length(btrim(autorite)) BETWEEN 2 AND 200),
    recue_le DATE NOT NULL,
    -- Personne visée : l'objet racine gelé pendant la réquisition.
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    -- La réquisition est TOUJOURS jointe : « aucune remise sans la réquisition » (CL27-25).
    piece_document_id UUID NOT NULL,
    gel_id UUID,
    etat TEXT NOT NULL DEFAULT 'recue' CHECK (etat IN ('recue', 'close')),
    enregistree_par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    close_le TIMESTAMPTZ,
    close_par_compte_id UUID REFERENCES ent_user (id),
    close_motif TEXT CHECK (close_motif IS NULL OR length(btrim(close_motif)) BETWEEN 3 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_requisition_id_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cons_requisition_ref_uq UNIQUE (etablissement_id, reference),
    CONSTRAINT cons_requisition_close_coherente CHECK (
        (etat = 'close') = (close_le IS NOT NULL) AND (close_le IS NULL) = (close_par_compte_id IS NULL)
        AND (close_le IS NULL) = (close_motif IS NULL))
);

CREATE TABLE IF NOT EXISTS cons_requisition_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    requisition_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('extrait', 'papier', 'autre')),
    description TEXT NOT NULL CHECK (length(btrim(description)) BETWEEN 3 AND 500),
    accuse_document_id UUID,
    remis_par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    remis_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_requisition_remise_fk FOREIGN KEY (etablissement_id, requisition_id)
        REFERENCES cons_requisition (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS cons_fin_contrat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_termine_le DATE NOT NULL,
    suppression_prevue_le DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'annoncee' CHECK (etat IN (
        'annoncee', 'export_verifie', 'suppression_approuvee', 'supprimee', 'annulee')),
    export_reference TEXT CHECK (export_reference IS NULL OR length(btrim(export_reference)) BETWEEN 2 AND 200),
    export_verifie_le TIMESTAMPTZ,
    export_verifie_par_compte_id UUID REFERENCES ent_user (id),
    -- R-RG24 : les archives définitives et les catégories à visa sont remises, jamais détruites sans visa.
    archives_remises_le DATE,
    archives_remises_a TEXT CHECK (archives_remises_a IS NULL OR length(btrim(archives_remises_a)) BETWEEN 2 AND 200),
    supprimee_le TIMESTAMPTZ,
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR length(btrim(annulee_motif)) BETWEEN 3 AND 500),
    cree_par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_fin_contrat_id_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cons_fin_contrat_dates CHECK (suppression_prevue_le >= contrat_termine_le),
    CONSTRAINT cons_fin_contrat_export_coherent CHECK (
        (export_reference IS NULL) = (export_verifie_le IS NULL)
        AND (export_verifie_le IS NULL) = (export_verifie_par_compte_id IS NULL)),
    CONSTRAINT cons_fin_contrat_archives_coherent CHECK (
        (archives_remises_le IS NULL) = (archives_remises_a IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS cons_fin_contrat_ouverte_uq
    ON cons_fin_contrat (etablissement_id) WHERE etat NOT IN ('supprimee', 'annulee');

CREATE TABLE IF NOT EXISTS cons_fin_contrat_approbation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fin_contrat_id UUID NOT NULL,
    par_compte_id UUID NOT NULL REFERENCES ent_user (id),
    par_personne_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_fin_contrat_appr_personne_uq UNIQUE (etablissement_id, fin_contrat_id, par_personne_id),
    CONSTRAINT cons_fin_contrat_appr_compte_uq UNIQUE (etablissement_id, fin_contrat_id, par_compte_id),
    CONSTRAINT cons_fin_contrat_appr_fk FOREIGN KEY (etablissement_id, fin_contrat_id)
        REFERENCES cons_fin_contrat (etablissement_id, id) ON DELETE RESTRICT
);

-- Les remises sont une preuve : ajout seul.
CREATE OR REPLACE FUNCTION cons_requisition_remise_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'cons_requisition_remise est en ajout seul (% interdit)', TG_OP USING ERRCODE = '42501';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
CREATE OR REPLACE TRIGGER cons_requisition_remise_ajout_seul_trg
    BEFORE UPDATE OR DELETE ON cons_requisition_remise FOR EACH ROW EXECUTE FUNCTION cons_requisition_remise_ajout_seul();
CREATE OR REPLACE TRIGGER cons_requisition_remise_sans_truncate_trg
    BEFORE TRUNCATE ON cons_requisition_remise FOR EACH STATEMENT EXECUTE FUNCTION cons_requisition_remise_ajout_seul();

-- Garde en base : la suppression de l'établissement n'est enregistrée qu'avec la double approbation, l'export
-- vérifié et les archives remises (R-RG24).
CREATE OR REPLACE FUNCTION cons_fin_contrat_garde() RETURNS trigger AS $$
DECLARE
    nb INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cons_fin_contrat : la fin de contrat ne se supprime pas' USING ERRCODE = '42501';
    END IF;
    IF NEW.etat IN ('suppression_approuvee', 'supprimee') AND NEW.etat IS DISTINCT FROM OLD.etat THEN
        IF NEW.export_verifie_le IS NULL THEN
            RAISE EXCEPTION 'cons_fin_contrat : export final non vérifié' USING ERRCODE = '42501';
        END IF;
        SELECT count(*) INTO nb FROM public.cons_fin_contrat_approbation a
         WHERE a.etablissement_id = NEW.etablissement_id AND a.fin_contrat_id = NEW.id;
        IF nb < 2 THEN
            RAISE EXCEPTION 'cons_fin_contrat : deux personnes distinctes doivent approuver (% sur 2)', nb
                USING ERRCODE = '42501';
        END IF;
    END IF;
    IF NEW.etat = 'supprimee' AND NEW.etat IS DISTINCT FROM OLD.etat AND NEW.archives_remises_le IS NULL THEN
        RAISE EXCEPTION 'cons_fin_contrat : archives non remises (R-RG24)' USING ERRCODE = '42501';
    END IF;
    IF OLD.etat IN ('supprimee', 'annulee') AND NEW.etat IS DISTINCT FROM OLD.etat THEN
        RAISE EXCEPTION 'cons_fin_contrat : état final' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
CREATE OR REPLACE TRIGGER cons_fin_contrat_garde_trg
    BEFORE UPDATE OR DELETE ON cons_fin_contrat FOR EACH ROW EXECUTE FUNCTION cons_fin_contrat_garde();

SELECT ent_rls_poser(ARRAY['cons_requisition', 'cons_requisition_remise', 'cons_fin_contrat', 'cons_fin_contrat_approbation']);
