-- 2604 — Socle 30 (assistant IA), lot CH2 : compteurs de consommation de l'IA, une ligne par jour, personne et tâche.
--
-- Créée ici, remplie par le lot CH11 (quotas et coûts). **Reconstructible** depuis `ent_ia_journal` : aucune vérité propre.
-- Aucune colonne JSON, aucun tableau, aucun BYTEA (D-036). Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_consommation (
    etablissement_id  UUID NOT NULL,
    jour              DATE NOT NULL,
    user_id           UUID NOT NULL,
    tache_code        TEXT NOT NULL,
    nb_demandes       INTEGER NOT NULL DEFAULT 0,
    nb_avec_modele    INTEGER NOT NULL DEFAULT 0,
    jetons_entree     BIGINT NOT NULL DEFAULT 0,
    jetons_sortie     BIGINT NOT NULL DEFAULT 0,
    cout_micro_euros  BIGINT NOT NULL DEFAULT 0,
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, jour, user_id, tache_code),
    CONSTRAINT ent_ia_consommation_tache_chk CHECK (tache_code ~ '^[a-z][a-z0-9_.]{1,79}$'),
    CONSTRAINT ent_ia_consommation_valeurs_chk CHECK (
        nb_demandes >= 0 AND nb_avec_modele >= 0 AND nb_avec_modele <= nb_demandes
        AND jetons_entree >= 0 AND jetons_sortie >= 0 AND cout_micro_euros >= 0)
);
CREATE INDEX IF NOT EXISTS ent_ia_consommation_jour_idx ON public.ent_ia_consommation (etablissement_id, jour);

SELECT ent_rls_poser(ARRAY['ent_ia_consommation']);
