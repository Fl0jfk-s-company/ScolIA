-- 6458 — Socle 27 (RGPD) : la personne qui vérifie l'identité du demandeur n'est pas celle qui assemble l'extrait d'accès (audit du
-- 2026-12-22, sante-01). Seule, elle pourrait enregistrer une demande au nom d'une famille, se déclarer convaincue de son identité et sortir tout
-- le dossier d'un élève. Réglage par établissement, coché par défaut (1), pour l'école où une seule personne traite ces demandes (0) ; il se
-- range avec les autres réglages d'accès, journalisés dans `rgp_reglage_journal`. Additive et rejouable.
ALTER TABLE public.rgp_reglage
    ADD COLUMN IF NOT EXISTS extrait_deux_personnes INTEGER NOT NULL DEFAULT 1;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'public.rgp_reglage'::regclass AND conname = 'rgp_reglage_extrait_deux_personnes_chk') THEN
        ALTER TABLE public.rgp_reglage ADD CONSTRAINT rgp_reglage_extrait_deux_personnes_chk CHECK (extrait_deux_personnes IN (0, 1));
    END IF;
END
$$;
