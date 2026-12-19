-- 2607 — Socle 30 (assistant IA), lot CH5a : préférences d'usage et formation obligatoire (art. 4 du règlement européen sur l'IA).
--
-- Préférences **typées**, sans mémoire de faits (R-CH9) : un ton et une langue de réponse parmi des listes fermées. La formation est une trace
-- datée par personne et par version du support. Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_preference (
    etablissement_id  UUID NOT NULL,
    user_id           UUID NOT NULL,
    ton               TEXT NOT NULL DEFAULT 'neutre',
    langue            TEXT NOT NULL DEFAULT 'fr',
    maj_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id),
    CONSTRAINT ent_ia_preference_ton_chk CHECK (ton IN ('neutre', 'court', 'detaille')),
    CONSTRAINT ent_ia_preference_langue_chk CHECK (langue ~ '^[a-z]{2,3}$')
);

CREATE TABLE IF NOT EXISTS public.ent_ia_formation (
    etablissement_id  UUID NOT NULL,
    user_id           UUID NOT NULL,
    version_support   INTEGER NOT NULL,
    suivie_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id, version_support),
    CONSTRAINT ent_ia_formation_version_chk CHECK (version_support >= 1)
);

SELECT ent_rls_poser(ARRAY['ent_ia_preference', 'ent_ia_formation']);
