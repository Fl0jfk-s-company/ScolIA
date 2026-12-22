-- 5515 — Socle 25 (paiements), contre-revue des lots P1d et P9 : clé d'idempotence facultative sur les règlements et les
-- recharges de porte-monnaie. Un second envoi avec la même clé (double clic, nouvel essai réseau) n'est jamais
-- enregistré deux fois : même contenu, l'existant est rendu ; contenu différent, refus. Colonnes nullables : les lignes existantes et les clients sans clé ne changent pas.
ALTER TABLE public.ent_fin_reglement ADD COLUMN IF NOT EXISTS cle_idempotence TEXT
    CHECK (cle_idempotence IS NULL OR char_length(cle_idempotence) BETWEEN 8 AND 100);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_reglement_cle_uq
    ON public.ent_fin_reglement (etablissement_id, cle_idempotence) WHERE cle_idempotence IS NOT NULL;

ALTER TABLE public.ent_fin_porte_monnaie_mouvement ADD COLUMN IF NOT EXISTS cle_idempotence TEXT
    CHECK (cle_idempotence IS NULL OR char_length(cle_idempotence) BETWEEN 8 AND 100);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_pm_mouvement_cle_uq
    ON public.ent_fin_porte_monnaie_mouvement (etablissement_id, cle_idempotence) WHERE cle_idempotence IS NOT NULL;
