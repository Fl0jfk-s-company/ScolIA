-- 749 — Socle 42 : la reprise des séjours de Next.js accepte le statut `INSCRIPTIONS_OUVERTES` (circuit v2), repris en « ouverte »
-- (« close » si le retour est passé). Élargit la contrainte de 647 ; ajout seul, aucune donnée touchée.
DO $$
BEGIN
    ALTER TABLE ent_sortie_reprise_sejour DROP CONSTRAINT IF EXISTS ent_sortie_reprise_sejour_statut_source_check;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_reprise_sejour_statut_source_v2_chk') THEN
        ALTER TABLE ent_sortie_reprise_sejour ADD CONSTRAINT ent_sortie_reprise_sejour_statut_source_v2_chk CHECK (statut_source IN (
            'BROUILLON', 'EN_ATTENTE_VALIDATION', 'EN_ATTENTE_DIR_INITIAL', 'PROF_LOGISTICS',
            'EN_ATTENTE_BUS_SIGNATURE', 'EN_ATTENTE_COMPTA', 'EN_ATTENTE_DIR_FINAL',
            'FINALISE_DIR_ATTENTE_ELEVES', 'INSCRIPTIONS_OUVERTES', 'VALIDE', 'BESOIN_MODIFICATION', 'REJETE', 'ANNULE',
            'SEANCE_ANNULEE'));
    END IF;
END $$;
