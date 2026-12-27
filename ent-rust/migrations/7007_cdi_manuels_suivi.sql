-- 7007 — Socle 45 (CDI), lot BIB8 (suite) : campagnes datées, kits préparés, accusé de réception et réglage des manuels
-- (`45_CDI.md` §11, CDI-184, 185, 187, 190). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_manuel_reglage (
    etablissement_id  UUID PRIMARY KEY,
    accuse_actif      BOOLEAN NOT NULL DEFAULT false,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par       UUID
);

CREATE TABLE IF NOT EXISTS public.ent_manuel_campagne (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    sorte             TEXT NOT NULL,
    libelle           TEXT NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    close_le          TIMESTAMPTZ,
    CONSTRAINT ent_manuel_campagne_sorte_chk CHECK (sorte IN ('distribution', 'retour')),
    CONSTRAINT ent_manuel_campagne_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_manuel_campagne_etab_id_uniq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_manuel_passage (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    campagne_id       UUID NOT NULL,
    classe_id         UUID NOT NULL,
    jour              DATE NOT NULL,
    heure             TIME,
    lieu              TEXT NOT NULL DEFAULT '',
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_manuel_passage_lieu_chk CHECK (char_length(lieu) <= 120),
    CONSTRAINT ent_manuel_passage_uniq UNIQUE (etablissement_id, campagne_id, classe_id),
    CONSTRAINT ent_manuel_passage_campagne_fkey FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_manuel_campagne (etablissement_id, id)
);

-- Kit : exemplaire réservé à un élève, pas encore remis (l'exemplaire est « exclu du prêt »).
CREATE TABLE IF NOT EXISTS public.ent_manuel_kit (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    titre_id          UUID NOT NULL,
    exemplaire_id     UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    CONSTRAINT ent_manuel_kit_exemplaire_uniq UNIQUE (etablissement_id, exemplaire_id),
    CONSTRAINT ent_manuel_kit_eleve_uniq UNIQUE (etablissement_id, titre_id, eleve_id),
    CONSTRAINT ent_manuel_kit_titre_fkey FOREIGN KEY (etablissement_id, titre_id)
        REFERENCES public.ent_manuel_titre (etablissement_id, id),
    CONSTRAINT ent_manuel_kit_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_manuel_accuse (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    liste             TEXT[] NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    demande_par       UUID,
    accuse_le         TIMESTAMPTZ,
    accuse_par        UUID
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_manuel_accuse_attente_uniq ON public.ent_manuel_accuse (etablissement_id, eleve_id) WHERE accuse_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_manuel_reglage', 'ent_manuel_campagne', 'ent_manuel_passage', 'ent_manuel_kit', 'ent_manuel_accuse']);
