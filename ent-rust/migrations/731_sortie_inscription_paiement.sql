-- 731 — Socle 42 (voyages) : date limite d'inscription et modalités de paiement annoncées aux familles.
--
-- * `inscription_limite` : dernier jour pour inscrire l'enfant (date de l'établissement), au plus tard le jour du départ
--   (contrôle applicatif à la saisie : la date de départ est un instant, la limite un jour).
-- * `paiement_modalites` : texte libre court (échéances, moyens acceptés, à qui remettre) affiché à la famille ; le prix
--   annoncé reste dans `ent_sortie_prix_fige` et le suivi des versements dans `ent_sortie_versement`.
-- Additive et rejouable ; aucune donnée d'élève ; aucune nouvelle table (RLS déjà posée sur `ent_sortie`).

ALTER TABLE ent_sortie ADD COLUMN IF NOT EXISTS inscription_limite DATE;
ALTER TABLE ent_sortie ADD COLUMN IF NOT EXISTS paiement_modalites TEXT
    CHECK (paiement_modalites IS NULL OR length(btrim(paiement_modalites)) BETWEEN 1 AND 1000);
