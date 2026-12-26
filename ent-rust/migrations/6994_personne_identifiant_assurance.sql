-- Socle 4, lot A10 (§8.11) : identifiants officiels des personnes (responsables) et attestations d'assurance scolaire
-- de l'élève. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_personne_identifiant (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    personne_id       UUID NOT NULL,
    systeme           TEXT NOT NULL CHECK (systeme IN ('siecle_personne', 'onde_responsable', 'aaf_jointure', 'ancien_logiciel')),
    valeur            TEXT NOT NULL CHECK (char_length(btrim(valeur)) BETWEEN 1 AND 80),
    cree_par          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoque_le        TIMESTAMPTZ,
    revoque_par       UUID,
    FOREIGN KEY (etablissement_id, personne_id) REFERENCES public.ent_personne (etablissement_id, id) ON DELETE CASCADE
);

-- Un identifiant actif désigne une seule personne ; une personne en a un seul actif par système.
CREATE UNIQUE INDEX IF NOT EXISTS ent_personne_identifiant_valeur_uq
    ON public.ent_personne_identifiant (etablissement_id, systeme, valeur) WHERE revoque_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_personne_identifiant_personne_uq
    ON public.ent_personne_identifiant (etablissement_id, personne_id, systeme) WHERE revoque_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_eleve_assurance (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id          UUID NOT NULL,
    assureur          TEXT NOT NULL CHECK (char_length(btrim(assureur)) BETWEEN 1 AND 120),
    numero_contrat    TEXT CHECK (numero_contrat IS NULL OR char_length(numero_contrat) <= 60),
    garanties         TEXT[] NOT NULL CHECK (cardinality(garanties) >= 1
                          AND garanties <@ ARRAY['responsabilite_civile', 'individuelle_accident']::text[]),
    du                DATE NOT NULL,
    au                DATE NOT NULL,
    verifiee_par      UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (au >= du),
    FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_eleve_assurance_eleve_idx
    ON public.ent_eleve_assurance (etablissement_id, eleve_id, au DESC);

SELECT public.ent_rls_poser(ARRAY['ent_personne_identifiant', 'ent_eleve_assurance']);
