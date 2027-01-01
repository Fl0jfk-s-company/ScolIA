-- 8753 — Socle 48, CG1 : comptabilisation planifiée des factures, règlements et rejets (en brouillard, à relire).
-- Réglable par établissement, activée par défaut ; elle ne remonte jamais avant son activation. Additive et rejouable.
ALTER TABLE public.ent_cg_entite ADD COLUMN IF NOT EXISTS comptabilisation_auto BOOLEAN NOT NULL DEFAULT TRUE;
ALTER TABLE public.ent_cg_entite ADD COLUMN IF NOT EXISTS comptabilisation_auto_depuis DATE NOT NULL DEFAULT CURRENT_DATE;
