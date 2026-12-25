-- 2635 — Socle 30 (assistant IA), lot CH7b : base documentaire de l'établissement.
--
-- Entrées de documentation que l'assistant peut citer : titre, public visé, extrait de texte (public par construction, borné),
-- lien facultatif vers le document source du socle 7 (sans clé étrangère : le retrait du source ne casse pas l'historique).
-- Une entrée n'est servie que **validée** (par une autre personne que l'auteur) et **non retirée**, au public visé : ce filtre est
-- appliqué dans la requête. Un texte ne se modifie pas : on retire et on republie. Aucune colonne JSON, tableau ou BYTEA. Additive ;
-- fin de tableau (règle 38).

CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE EXTENSION IF NOT EXISTS unaccent;

CREATE TABLE IF NOT EXISTS public.ent_ia_documentation (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    titre             TEXT NOT NULL,
    public_vise       TEXT NOT NULL,
    texte             TEXT NOT NULL,
    document_source_id UUID,
    cree_par          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    validee_par       UUID,
    validee_le        TIMESTAMPTZ,
    retiree_par       UUID,
    retiree_le        TIMESTAMPTZ,
    CONSTRAINT ent_ia_documentation_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    CONSTRAINT ent_ia_documentation_texte_chk CHECK (char_length(btrim(texte)) BETWEEN 1 AND 20000),
    CONSTRAINT ent_ia_documentation_public_chk CHECK (public_vise IN ('personnels', 'familles', 'eleves', 'tous')),
    CONSTRAINT ent_ia_documentation_validation_chk CHECK (
        (validee_par IS NULL AND validee_le IS NULL) OR (validee_par IS NOT NULL AND validee_le IS NOT NULL)
    ),
    CONSTRAINT ent_ia_documentation_deux_personnes_chk CHECK (validee_par IS NULL OR validee_par <> cree_par),
    CONSTRAINT ent_ia_documentation_retrait_chk CHECK (
        (retiree_par IS NULL AND retiree_le IS NULL) OR (retiree_par IS NOT NULL AND retiree_le IS NOT NULL)
    ),
    CONSTRAINT ent_ia_documentation_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_documentation_etab_idx ON public.ent_ia_documentation (etablissement_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_ia_documentation_plein_texte_idx ON public.ent_ia_documentation
    USING GIN (to_tsvector('french', ent_unaccent(titre || ' ' || texte))) WHERE validee_le IS NOT NULL AND retiree_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_ia_documentation_titre_trgm_idx ON public.ent_ia_documentation
    USING GIN (ent_unaccent(lower(titre)) gin_trgm_ops);

SELECT ent_rls_poser(ARRAY['ent_ia_documentation']);
