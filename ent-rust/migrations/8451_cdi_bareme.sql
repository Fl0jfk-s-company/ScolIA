-- 8451 — Socle 45 (CDI), lot BIB7 en mode suivi (S-4513) : barème des pertes et montant porté sur chaque constat,
-- avec la référence de l'outil comptable. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cdi_bareme (
    etablissement_id        UUID PRIMARY KEY,
    forfait_perte_centimes  INTEGER NOT NULL DEFAULT 1500,
    degradation_pourcent    INTEGER NOT NULL DEFAULT 50,
    modifie_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par             UUID,
    CONSTRAINT ent_cdi_bareme_forfait_chk CHECK (forfait_perte_centimes BETWEEN 0 AND 1000000),
    CONSTRAINT ent_cdi_bareme_pourcent_chk CHECK (degradation_pourcent BETWEEN 0 AND 100)
);
ALTER TABLE public.ent_cdi_perte ADD COLUMN IF NOT EXISTS montant_centimes INTEGER;
ALTER TABLE public.ent_cdi_perte ADD COLUMN IF NOT EXISTS reference_externe TEXT;

SELECT ent_rls_poser(ARRAY['ent_cdi_bareme']);
