-- 2611 — Socle 26, lot B1 : motif codé des refus et annulations (`docs/socles/26_BOURSES.md` Q5). Additive et rejouable.
--
-- Le texte libre du motif (`motif`) reste réservé au personnel : il peut contenir des éléments de situation. La famille et
-- l'élève majeur ne lisent que le motif codé. Aucune nouvelle table : la RLS de `brs_dossier` et `brs_dossier_historique` couvre
-- les colonnes ajoutées ; le journal reste en ajout seul.

ALTER TABLE public.brs_dossier ADD COLUMN IF NOT EXISTS motif_code TEXT;
ALTER TABLE public.brs_dossier_historique ADD COLUMN IF NOT EXISTS motif_code TEXT;

ALTER TABLE public.brs_dossier DROP CONSTRAINT IF EXISTS brs_dossier_motif_code_ck;
ALTER TABLE public.brs_dossier ADD CONSTRAINT brs_dossier_motif_code_ck CHECK (
    motif_code IS NULL OR motif_code IN
        ('plafond_depasse', 'depot_tardif', 'pieces_manquantes', 'hors_conditions', 'doublon', 'changement_de_situation', 'erreur_de_saisie', 'autre')
);
ALTER TABLE public.brs_dossier_historique DROP CONSTRAINT IF EXISTS brs_dossier_historique_motif_code_ck;
ALTER TABLE public.brs_dossier_historique ADD CONSTRAINT brs_dossier_historique_motif_code_ck CHECK (
    motif_code IS NULL OR motif_code IN
        ('plafond_depasse', 'depot_tardif', 'pieces_manquantes', 'hors_conditions', 'doublon', 'changement_de_situation', 'erreur_de_saisie', 'autre')
);
