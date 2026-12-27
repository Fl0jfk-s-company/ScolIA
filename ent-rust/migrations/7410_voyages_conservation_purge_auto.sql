-- 7410 — Socle 42, lot V15 (suite) : purge automatique des données de voyage (conception 42 §21.3, R-S42).
-- Le passage quotidien purge seul ce qui est échu : la trace n'a alors pas d'auteur (fait_par_user_id NULL = le système), et la
-- catégorie « copies_identite » (pièces déposées par les familles) devient purgeable. Additive et rejouable ; la trace reste en ajout seul.

ALTER TABLE ent_sortie_purge DROP CONSTRAINT IF EXISTS ent_sortie_purge_categorie_check;
ALTER TABLE ent_sortie_purge ADD CONSTRAINT ent_sortie_purge_categorie_check CHECK (categorie IN (
    'contacts_chauffeur', 'courrier_non_rattache', 'copies_identite'));
ALTER TABLE ent_sortie_purge ALTER COLUMN fait_par_user_id DROP NOT NULL;
