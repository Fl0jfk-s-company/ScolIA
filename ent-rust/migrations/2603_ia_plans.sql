-- 2603 — Socle 30 (assistant IA), lot CH6b : plans à étapes et file des tâches longues.
--
-- Plan : 2 à 5 étapes, une commande du registre par étape, **une carte par commande** (R-CH17). L'étape suivante n'est préparée qu'après
-- l'exécution de la précédente (règle du domaine pur `ent_ia::plan`, recontrôlée ici par les états). Aucun contenu : seulement des codes.
-- File des tâches longues : **volatile** (neutralisée à la restauration) ; les droits de la personne sont relus à l'exécution.
-- Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_plan (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id      UUID NOT NULL,
    proprietaire_user_id  UUID NOT NULL,
    cree_le               TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le                TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_plan_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_plan_proprio_idx ON public.ent_ia_plan (etablissement_id, proprietaire_user_id, maj_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_ia_plan_etape (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    plan_id           UUID NOT NULL,
    rang              INTEGER NOT NULL,
    commande_code     TEXT NOT NULL,
    etat              TEXT NOT NULL DEFAULT 'prevue',
    maj_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_plan_etape_rang_chk CHECK (rang BETWEEN 1 AND 5),
    CONSTRAINT ent_ia_plan_etape_etat_chk CHECK (etat IN ('prevue', 'preparee', 'executee', 'abandonnee', 'echec')),
    CONSTRAINT ent_ia_plan_etape_code_chk CHECK (char_length(commande_code) BETWEEN 1 AND 120),
    CONSTRAINT ent_ia_plan_etape_fk FOREIGN KEY (etablissement_id, plan_id) REFERENCES public.ent_ia_plan (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_ia_plan_etape_rang_uniq UNIQUE (etablissement_id, plan_id, rang)
);

CREATE TABLE IF NOT EXISTS public.ent_ia_tache_file (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    user_id           UUID NOT NULL,
    tache_code        TEXT NOT NULL,
    etat              TEXT NOT NULL DEFAULT 'en_file',
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    a_notifier        BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT ent_ia_tache_file_etat_chk CHECK (etat IN ('en_file', 'en_cours', 'terminee', 'echec', 'interrompue')),
    CONSTRAINT ent_ia_tache_file_code_chk CHECK (char_length(tache_code) BETWEEN 1 AND 80)
);
CREATE INDEX IF NOT EXISTS ent_ia_tache_file_user_idx ON public.ent_ia_tache_file (etablissement_id, user_id, cree_le DESC);

SELECT ent_rls_poser(ARRAY['ent_ia_plan', 'ent_ia_plan_etape', 'ent_ia_tache_file']);
