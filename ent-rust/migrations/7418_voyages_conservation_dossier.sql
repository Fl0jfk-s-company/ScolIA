-- 7418 — Socle 42, lot V15 (catégories restantes) : la trace de purge accepte toutes les catégories de conservation (conception 42 §21.3).
-- `autorisations_parentales` (scans de coupons signés, fin d'année scolaire + 1 an) et `dossier` (listes nominatives, autorisations
-- d'adultes et pièces du bilan, 5 ans après la fin de l'année scolaire) deviennent purgeables depuis cette base. La liste complète est
-- reposée (surensemble de 7410) : le rejeu, dans un ordre quelconque avec d'autres extensions de la même liste, ne retire aucune catégorie.
-- Additive et rejouable ; la trace reste en ajout seul.

ALTER TABLE ent_sortie_purge DROP CONSTRAINT IF EXISTS ent_sortie_purge_categorie_check;
ALTER TABLE ent_sortie_purge ADD CONSTRAINT ent_sortie_purge_categorie_check CHECK (categorie IN (
    'contacts_chauffeur', 'courrier_non_rattache', 'copies_identite', 'fiches_hors_ligne', 'journal_photos',
    'autorisations_parentales', 'dossier', 'pieces_comptables'));
