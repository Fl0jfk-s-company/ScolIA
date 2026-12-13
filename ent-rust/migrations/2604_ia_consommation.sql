-- 2604 — Socle 30 (assistant IA), lot CH11 : compteurs de consommation du modèle (quotas du jour, plafond du mois).
--
-- Une ligne par jour (heure de Paris) × personne × tâche, mise à jour **atomiquement** par `INSERT … ON CONFLICT DO UPDATE` dans la transaction
-- de la demande. Les compteurs sont **reconstructibles** depuis le journal de l'IA (2601) : la table peut être supprimée volontairement et
-- reconstruite (`ia_consommation_reconstruire`). Seules les demandes **avec modèle** sont comptées ; le déterministe n'a ni quota ni plafond
-- (R-CH25). Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_consommation (
    etablissement_id  UUID NOT NULL,
    jour              DATE NOT NULL,
    user_id           UUID NOT NULL,
    tache_code        TEXT NOT NULL,
    nb_appels         INTEGER NOT NULL DEFAULT 0,
    jetons_entree     BIGINT NOT NULL DEFAULT 0,
    jetons_sortie     BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (etablissement_id, jour, user_id, tache_code),
    CONSTRAINT ent_ia_consommation_positif_chk CHECK (nb_appels >= 0 AND jetons_entree >= 0 AND jetons_sortie >= 0),
    CONSTRAINT ent_ia_consommation_tache_chk CHECK (char_length(tache_code) BETWEEN 1 AND 80)
);
CREATE INDEX IF NOT EXISTS ent_ia_consommation_jour_idx ON public.ent_ia_consommation (etablissement_id, jour);

SELECT ent_rls_poser(ARRAY['ent_ia_consommation']);
