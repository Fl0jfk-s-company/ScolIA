-- Socle 44, RM4 : la demande d'intervention connaît la salle ; le gestionnaire peut la fermer (indisponibilité du
-- référentiel) puis la rouvrir après vérification.
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS salle_id UUID;
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS indisponibilite_id UUID;
CREATE INDEX IF NOT EXISTS ent_materiel_intervention_salle_ix
    ON public.ent_materiel_intervention (etablissement_id, salle_id);
