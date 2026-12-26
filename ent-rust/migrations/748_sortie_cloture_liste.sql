-- 748 — Socle 42, lot VE-A4 : clôture des inscriptions (clôture anticipée), alerte « signatures en attente »
-- à la clôture, et document « liste officielle » (PDF). Ajout seul : aucune donnée existante n'est touchée.

-- Clôture anticipée par l'organisateur (en plus de la date limite `inscription_limite`, qui s'applique seule).
ALTER TABLE ent_sortie ADD COLUMN IF NOT EXISTS inscriptions_closes_le TIMESTAMPTZ;
ALTER TABLE ent_sortie ADD COLUMN IF NOT EXISTS inscriptions_closes_par_user_id UUID;

-- Nouveau rappel de l'organisateur : des signatures bloquent encore des élèves une fois les inscriptions closes.
DO $$
BEGIN
    ALTER TABLE ent_sortie_rappel DROP CONSTRAINT IF EXISTS ent_sortie_rappel_code_check;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_rappel_code_v3_chk') THEN
        ALTER TABLE ent_sortie_rappel ADD CONSTRAINT ent_sortie_rappel_code_v3_chk CHECK (code IN (
            'reunion_parents', 'dossier_bloque', 'effectif', 'liste_car', 'communication_parents',
            'signatures_en_attente'));
    END IF;
END $$;

-- Nouveau type de document : la liste officielle des participants et des accompagnateurs.
DO $$
BEGIN
    ALTER TABLE ent_sortie_document DROP CONSTRAINT IF EXISTS ent_sortie_document_type_v1_chk;
    ALTER TABLE ent_sortie_document DROP CONSTRAINT IF EXISTS ent_sortie_document_type_check;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v3_chk') THEN
        ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v3_chk CHECK (
            type IN ('budget', 'circulaire', 'demande_devis', 'devis', 'bon_commande', 'avenant',
                     'ordre_mission', 'autorisation_adulte', 'liste_nominative', 'liste_officielle'));
    END IF;
END $$;
