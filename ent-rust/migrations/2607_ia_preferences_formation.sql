-- 2607 — Socle 30 (assistant IA), lot CH5a : préférences d'usage et formation suivie (art. 4 du règlement européen sur l'IA).
--
-- Préférences **typées** (ton, longueur) : aucune mémoire de faits sur la personne (R-CH9). Formation : une ligne par personne, avec la
-- version du contenu suivi ; l'établissement peut l'exiger (`ent_ia_reglage.formation_obligatoire`).
-- Aucune colonne JSON, aucun tableau, aucun BYTEA (D-036). Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_preference (
    etablissement_id   UUID NOT NULL,
    user_id            UUID NOT NULL,
    ton                TEXT NOT NULL DEFAULT 'neutre',
    longueur           TEXT NOT NULL DEFAULT 'courte',
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id),
    CONSTRAINT ent_ia_preference_ton_chk CHECK (ton IN ('neutre', 'chaleureux', 'formel')),
    CONSTRAINT ent_ia_preference_longueur_chk CHECK (longueur IN ('courte', 'moyenne', 'detaillee'))
);

CREATE TABLE IF NOT EXISTS public.ent_ia_formation (
    etablissement_id   UUID NOT NULL,
    user_id            UUID NOT NULL,
    version_contenu    SMALLINT NOT NULL DEFAULT 1,
    suivie_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id),
    CONSTRAINT ent_ia_formation_version_chk CHECK (version_contenu BETWEEN 1 AND 1000)
);

SELECT ent_rls_poser(ARRAY['ent_ia_preference', 'ent_ia_formation']);
