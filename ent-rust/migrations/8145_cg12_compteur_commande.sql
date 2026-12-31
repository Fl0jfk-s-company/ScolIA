-- CG12 (socle 48, R-CG32) : activation du compteur de commande publique par établissement.
-- NULL : réglage automatique (actif pour un établissement public).
ALTER TABLE public.ent_cg_entite ADD COLUMN IF NOT EXISTS compteur_commande_publique BOOLEAN;
