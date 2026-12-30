-- 8453 — Socle 45 (CDI) : règlement du CDI (CDI-109) et ressources libres ou liens utiles (CDI-206), lus par tous.
-- Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cdi_reglement (
    etablissement_id  UUID PRIMARY KEY,
    texte             TEXT NOT NULL DEFAULT '',
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par       UUID,
    CONSTRAINT ent_cdi_reglement_texte_chk CHECK (char_length(texte) <= 8000)
);
CREATE TABLE IF NOT EXISTS public.ent_cdi_ressource (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    titre             TEXT NOT NULL,
    adresse           TEXT NOT NULL,
    rubrique          TEXT NOT NULL DEFAULT '',
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    CONSTRAINT ent_cdi_ressource_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 150),
    CONSTRAINT ent_cdi_ressource_adresse_chk CHECK (adresse LIKE 'https://%' AND char_length(adresse) <= 500),
    CONSTRAINT ent_cdi_ressource_rubrique_chk CHECK (char_length(rubrique) <= 80)
);
CREATE INDEX IF NOT EXISTS ent_cdi_ressource_idx ON public.ent_cdi_ressource (etablissement_id, rubrique, titre);

SELECT ent_rls_poser(ARRAY['ent_cdi_reglement', 'ent_cdi_ressource']);
