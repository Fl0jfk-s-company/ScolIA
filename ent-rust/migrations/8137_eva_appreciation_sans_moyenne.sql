-- 8137 — Socle 21, V16 : un organisme (conservatoire) peut rendre une appréciation sans moyenne. Nouveau statut
-- « appreciation » : sans valeur, texte obligatoire, publiable comme une moyenne. La garde est reprise de 478, seule la
-- condition de publication change.
ALTER TABLE eva_moyenne_externe DROP CONSTRAINT IF EXISTS eva_moyenne_externe_statut_check;
ALTER TABLE eva_moyenne_externe ADD CONSTRAINT eva_moyenne_externe_statut_check
    CHECK (statut IN ('moyenne', 'en_attente', 'dispense', 'appreciation')) NOT VALID;
ALTER TABLE eva_moyenne_externe DROP CONSTRAINT IF EXISTS eva_moyenne_externe_appreciation_chk;
ALTER TABLE eva_moyenne_externe ADD CONSTRAINT eva_moyenne_externe_appreciation_chk
    CHECK (statut <> 'appreciation' OR appreciation_transcrite IS NOT NULL) NOT VALID;
ALTER TABLE eva_moyenne_externe DROP CONSTRAINT IF EXISTS eva_moyenne_externe_publication_statut_chk;
ALTER TABLE eva_moyenne_externe ADD CONSTRAINT eva_moyenne_externe_publication_statut_chk
    CHECK (publiee_le IS NULL OR statut IN ('moyenne', 'appreciation')) NOT VALID;

CREATE OR REPLACE FUNCTION ent_trg_eva_moyenne_externe() RETURNS trigger LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    v_eleve uuid;
    v_motif text;
    v_contenu boolean;
    v_publication boolean;
    v_retrait_par uuid;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'eva_moyenne_externe : suppression physique interdite' USING ERRCODE = '23514';
    END IF;
    SELECT e.eleve_id INTO v_eleve FROM eva_enseignement_externe e
     WHERE e.etablissement_id = NEW.etablissement_id AND e.id = NEW.enseignement_externe_id;
    IF TG_OP = 'INSERT' THEN
        IF NEW.publiee_le IS NOT NULL OR NEW.publiee_par IS NOT NULL THEN
            RAISE EXCEPTION 'eva_moyenne_externe : une moyenne externe naît non publiée' USING ERRCODE = '23514';
        END IF;
        IF NOT eva_document_de_l_eleve(NEW.etablissement_id, v_eleve, NEW.document_id) THEN
            RAISE EXCEPTION 'eva_moyenne_externe : la pièce n''appartient pas à cet élève dans cet établissement'
                USING ERRCODE = '23514';
        END IF;
        NEW.motif_correction := NULL;
        NEW.dernier_motif_correction := NULL;
        NEW.retrait_par := NULL;
        NEW.dernier_retrait_par := NULL;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.enseignement_externe_id IS DISTINCT FROM OLD.enseignement_externe_id
       OR NEW.periode_id IS DISTINCT FROM OLD.periode_id OR NEW.bareme IS DISTINCT FROM OLD.bareme
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'eva_moyenne_externe : enseignement, période et barème ne changent pas' USING ERRCODE = '23514';
    END IF;
    v_motif := NEW.motif_correction;
    v_retrait_par := NEW.retrait_par;
    NEW.motif_correction := NULL;
    NEW.retrait_par := NULL;
    v_contenu := NEW.statut IS DISTINCT FROM OLD.statut OR NEW.valeur IS DISTINCT FROM OLD.valeur
              OR NEW.appreciation_transcrite IS DISTINCT FROM OLD.appreciation_transcrite
              OR NEW.document_id IS DISTINCT FROM OLD.document_id;
    v_publication := NEW.publiee_le IS DISTINCT FROM OLD.publiee_le OR NEW.publiee_par IS DISTINCT FROM OLD.publiee_par;
    -- Rien ne change : aucune écriture, aucun journal.
    IF NOT v_contenu AND NOT v_publication THEN
        RETURN NULL;
    END IF;
    IF v_contenu AND v_publication THEN
        RAISE EXCEPTION 'eva_moyenne_externe : on ne corrige pas et ne publie (ou retire) pas dans le même geste'
            USING ERRCODE = '23514';
    END IF;
    IF v_publication THEN
        IF OLD.publiee_le IS NULL THEN
            -- Publication (second geste) : une moyenne (F-3) ou une appréciation seule, jamais « en attente » ni « dispense ».
            IF NEW.statut NOT IN ('moyenne', 'appreciation') THEN
                RAISE EXCEPTION 'eva_moyenne_externe : seule une moyenne ou une appréciation se publie' USING ERRCODE = '23514';
            END IF;
        ELSE
            -- Retrait de publication : la ligne redevient non publiée, avec un motif tracé ; on ne « republie » pas
            -- d'un cran (changer la date ou l'auteur d'une publication) : on retire, puis on publie.
            IF NEW.publiee_le IS NOT NULL OR NEW.publiee_par IS NOT NULL THEN
                RAISE EXCEPTION 'eva_moyenne_externe : une publication ne se modifie pas, elle se retire (avec un motif)'
                    USING ERRCODE = '23514';
            END IF;
            IF v_motif IS NULL OR char_length(btrim(v_motif)) NOT BETWEEN 3 AND 500 THEN
                RAISE EXCEPTION 'eva_moyenne_externe : un retrait de publication porte un motif de 3 à 500 caractères'
                    USING ERRCODE = '23514';
            END IF;
            IF v_retrait_par IS NULL THEN
                RAISE EXCEPTION 'eva_moyenne_externe : un retrait de publication porte son auteur' USING ERRCODE = '23514';
            END IF;
            NEW.dernier_motif_correction := btrim(v_motif);
            NEW.dernier_retrait_par := v_retrait_par;
        END IF;
        RETURN NEW;
    END IF;
    -- Correction : motif de 3 à 500 caractères, pièce de l'élève ; si la ligne était publiée, elle REDEVIENT non
    -- publiée (la famille ne voit plus rien jusqu'à la nouvelle publication) ; le journal dit qu'elle était visible.
    IF v_motif IS NULL OR char_length(btrim(v_motif)) NOT BETWEEN 3 AND 500 THEN
        RAISE EXCEPTION 'eva_moyenne_externe : une correction porte un motif de 3 à 500 caractères' USING ERRCODE = '23514';
    END IF;
    IF NEW.document_id IS DISTINCT FROM OLD.document_id
       AND NOT eva_document_de_l_eleve(NEW.etablissement_id, v_eleve, NEW.document_id) THEN
        RAISE EXCEPTION 'eva_moyenne_externe : la pièce n''appartient pas à cet élève dans cet établissement'
            USING ERRCODE = '23514';
    END IF;
    NEW.dernier_motif_correction := btrim(v_motif);
    NEW.publiee_le := NULL;
    NEW.publiee_par := NULL;
    RETURN NEW;
END
$$;

ALTER TABLE eva_moyenne_externe VALIDATE CONSTRAINT eva_moyenne_externe_statut_check;
ALTER TABLE eva_moyenne_externe VALIDATE CONSTRAINT eva_moyenne_externe_appreciation_chk;
ALTER TABLE eva_moyenne_externe VALIDATE CONSTRAINT eva_moyenne_externe_publication_statut_chk;
