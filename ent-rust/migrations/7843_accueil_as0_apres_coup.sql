-- Socle 14 AS0 : contrôle de sortie saisi après coup (panne, portail sans écran). L'heure réelle du passage et le
-- motif de la saisie différée sont gardés à côté de la date d'enregistrement.
ALTER TABLE public.ent_sortie_controle
    ADD COLUMN IF NOT EXISTS heure_passage TIME,
    ADD COLUMN IF NOT EXISTS motif_saisie TEXT CHECK (motif_saisie IS NULL OR char_length(motif_saisie) <= 300);
