-- 8454 — Socle 44 : traitement d'une demande d'intervention (affectation, attente, temps, coût, transmission) et fiche
-- d'un bien (salle, garantie, valeur). Additive et rejouable.
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS affecte_user_id UUID;
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS attente_motif TEXT;
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS temps_minutes INTEGER;
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS cout_centimes BIGINT;
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS transmise_a TEXT;
ALTER TABLE public.ent_materiel_intervention ADD COLUMN IF NOT EXISTS transmise_le DATE;
ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS salle_id UUID;
ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS garantie_fin DATE;
ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS valeur_centimes BIGINT;
