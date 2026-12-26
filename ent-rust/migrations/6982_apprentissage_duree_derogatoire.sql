-- Socle 51 (VO45, 22 décembre 2026) : durée dérogatoire légale d'un contrat d'apprentissage (48 mois au plus au lieu de 36,
-- service-public.gouv.fr F2918). La RAISON n'est ni demandée ni enregistrée (elle peut être une donnée de santé) : une simple
-- case. Additive et rejouable.

ALTER TABLE public.ent_apprentissage_contrat ADD COLUMN IF NOT EXISTS duree_derogatoire BOOLEAN NOT NULL DEFAULT false;
