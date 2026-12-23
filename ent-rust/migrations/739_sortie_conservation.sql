-- 739 — Socle 42, lot V15a : conservation et purge des données de voyage (conception 42 §21.3, NJ-28, R-S42).
-- Chaque établissement peut raccourcir (jamais allonger au-delà du plafond légal du code) la durée de conservation d'une catégorie ;
-- sans règle propre, le défaut du code s'applique. Chaque purge laisse une trace en ajout seul : catégorie, nombre de lignes, jour,
-- auteur — jamais un nom ni un contenu. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_conservation_regle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN (
        'contacts_chauffeur', 'courrier_non_rattache', 'copies_identite', 'fiches_hors_ligne', 'journal_photos',
        'autorisations_parentales', 'dossier', 'pieces_comptables')),
    duree_jours INTEGER NOT NULL CHECK (duree_jours BETWEEN 0 AND 3660),
    modifiee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifiee_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_conservation_regle_uq UNIQUE (etablissement_id, categorie)
);

CREATE TABLE IF NOT EXISTS ent_sortie_purge (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN ('contacts_chauffeur', 'courrier_non_rattache')),
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 0),
    nb_objets INTEGER NOT NULL DEFAULT 0 CHECK (nb_objets >= 0),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par_user_id UUID NOT NULL
);

DROP TRIGGER IF EXISTS ent_sortie_purge_immuable ON ent_sortie_purge;
CREATE TRIGGER ent_sortie_purge_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_purge
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_conservation_regle', 'ent_sortie_purge']);
