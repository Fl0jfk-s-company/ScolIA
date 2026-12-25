-- 6459 — Facturation par payeur (`05_PAYEUR_FACTURATION.md`, M5 et M6). Additive et rejouable.
--
-- Rang de fratrie : par défaut, celui des enfants payés par le même compte ; la case « foyer de vie » compte les enfants de
-- tous les comptes d'un même foyer. Mandat à prélever : quand un compte a plusieurs mandats actifs (un par payeur), la
-- comptabilité désigne le bon ; sans désignation, rien n'est prélevé.

ALTER TABLE public.ent_fin_parametres
    ADD COLUMN IF NOT EXISTS fratrie_par_foyer_de_vie BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_fin_compte_payeur ADD COLUMN IF NOT EXISTS mandat_id UUID;
ALTER TABLE public.ent_fin_compte_payeur DROP CONSTRAINT IF EXISTS ent_fin_compte_payeur_mandat_fk;
ALTER TABLE public.ent_fin_compte_payeur ADD CONSTRAINT ent_fin_compte_payeur_mandat_fk
    FOREIGN KEY (etablissement_id, mandat_id) REFERENCES public.ent_fac_sepa_mandat (etablissement_id, id);
