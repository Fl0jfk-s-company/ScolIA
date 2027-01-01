-- I16 : date à laquelle les données d'un candidat non admis ont été effacées (dossier conservé, anonymisé).
ALTER TABLE ent_inscription_dossier ADD COLUMN IF NOT EXISTS efface_le TIMESTAMPTZ;

-- Socle 1 A8 : retrait demandé par la direction avec délai. Il s'applique seul à l'échéance.
ALTER TABLE ent_recuperation_passkey ADD COLUMN IF NOT EXISTS par_direction BOOLEAN NOT NULL DEFAULT false;

-- Socle 16 M8 : à la majorité, les responsables sortent des fils ouverts à propos de l'élève, mais pas de ceux qui
-- les concernent en leur nom propre (payeur, intendance ; les fils de foyer étaient déjà exclus).
CREATE OR REPLACE FUNCTION ent_msg_majorite_eleve(p_etab UUID, p_eleve UUID) RETURNS INTEGER
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    k INTEGER;
BEGIN
    UPDATE ent_msg_participant p
       SET au = now(), motif_sortie = 'majorite'
     WHERE p.etablissement_id = p_etab AND p.au IS NULL AND p.cote = 'famille' AND p.raison <> 'payeur'
       AND p.fil_id IN (SELECT f.id FROM ent_msg_fil f
                         WHERE f.etablissement_id = p_etab AND f.eleve_id = p_eleve
                           AND f.nature = 'famille' AND f.origine = 'personnel'
                           AND f.foyer_id IS NULL)
       AND NOT EXISTS (SELECT 1 FROM ent_msg_participant bp
                         JOIN ent_msg_boite b ON b.etablissement_id = bp.etablissement_id AND b.id = bp.boite_id
                        WHERE bp.etablissement_id = p.etablissement_id AND bp.fil_id = p.fil_id
                          AND b.code = 'intendance');
    GET DIAGNOSTICS k = ROW_COUNT;
    RETURN k;
END
$$;

-- Majorité saisie par erreur : une date de naissance corrigée rouvre les participations closes par ce motif.
CREATE OR REPLACE FUNCTION ent_msg_majorite_annuler(p_etab UUID, p_eleve UUID) RETURNS INTEGER
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    k INTEGER;
BEGIN
    UPDATE ent_msg_participant p
       SET au = NULL, motif_sortie = NULL
     WHERE p.etablissement_id = p_etab AND p.motif_sortie = 'majorite'
       AND p.fil_id IN (SELECT f.id FROM ent_msg_fil f WHERE f.etablissement_id = p_etab AND f.eleve_id = p_eleve)
       AND NOT EXISTS (SELECT 1 FROM ent_msg_participant q
                        WHERE q.fil_id = p.fil_id AND q.personne_id = p.personne_id AND q.au IS NULL)
       AND p.id = (SELECT q.id FROM ent_msg_participant q
                    WHERE q.fil_id = p.fil_id AND q.personne_id = p.personne_id AND q.motif_sortie = 'majorite'
                    ORDER BY q.au DESC, q.id LIMIT 1);
    GET DIAGNOSTICS k = ROW_COUNT;
    RETURN k;
END
$$;

-- Socle 4 A5 : jours (1 = lundi … 7 = dimanche) où une personne autorisée peut venir chercher l'élève.
-- Vide : tous les jours.
ALTER TABLE ent_eleve_contact_urgence ADD COLUMN IF NOT EXISTS jours_recuperation SMALLINT[] NOT NULL DEFAULT '{}'
    CHECK (jours_recuperation <@ ARRAY[1,2,3,4,5,6,7]::smallint[]);
ALTER TABLE ent_personne_fusion_contact_supprime
    ADD COLUMN IF NOT EXISTS jours_recuperation SMALLINT[] NOT NULL DEFAULT '{}';

-- Socle 1 A2 : date à partir de laquelle la passkey devient obligatoire pour les rôles cochés (vide : tout de suite).
ALTER TABLE ent_politique_securite ADD COLUMN IF NOT EXISTS passkey_obligatoire_le DATE;
