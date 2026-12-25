-- 2609 — Socle 30 (assistant IA), lot CH5b : incidents d'accès à une conversation de l'assistant (double validation, R-CH12).
--
-- Une conversation n'appartient qu'à son auteur. En cas d'incident grave (fuite, contenu illicite, signalement), **une personne ouvre,
-- une autre valide** (jamais la même) : l'accès au contenu dure alors 7 jours, chaque lecture est journalisée (sans contenu), l'auteur est
-- informé, et la conversation est **gelée** (aucun effacement, ni à l'échéance ni par son auteur) tant que l'incident n'est pas clos.
-- Pas de clé étrangère vers la conversation : l'incident reste au registre après l'effacement de celle-ci. Motif : liste fermée, aucun
-- texte libre. Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_incident (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    conversation_id   UUID NOT NULL,
    proprietaire_user_id UUID NOT NULL,
    motif             TEXT NOT NULL,
    etat              TEXT NOT NULL DEFAULT 'ouvert',
    ouvert_par        UUID NOT NULL,
    ouvert_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par        UUID,
    decide_le         TIMESTAMPTZ,
    acces_jusqu_au    TIMESTAMPTZ,
    clos_par          UUID,
    clos_le           TIMESTAMPTZ,
    CONSTRAINT ent_ia_incident_motif_chk CHECK (motif IN ('fuite_donnees', 'contenu_illicite', 'signalement_personne', 'enquete_interne', 'autre')),
    CONSTRAINT ent_ia_incident_etat_chk CHECK (etat IN ('ouvert', 'valide', 'refuse', 'clos')),
    CONSTRAINT ent_ia_incident_deux_personnes_chk CHECK (decide_par IS NULL OR decide_par <> ouvert_par),
    CONSTRAINT ent_ia_incident_decision_chk CHECK (
        (etat = 'ouvert' AND decide_par IS NULL AND decide_le IS NULL AND acces_jusqu_au IS NULL)
        OR (etat = 'refuse' AND decide_par IS NOT NULL AND decide_le IS NOT NULL AND acces_jusqu_au IS NULL)
        OR (etat IN ('valide', 'clos') AND (acces_jusqu_au IS NULL OR (decide_par IS NOT NULL AND decide_le IS NOT NULL AND acces_jusqu_au > decide_le AND acces_jusqu_au <= decide_le + interval '7 days')))
    ),
    CONSTRAINT ent_ia_incident_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_incident_conversation_idx ON public.ent_ia_incident (etablissement_id, conversation_id, etat);
CREATE INDEX IF NOT EXISTS ent_ia_incident_proprio_idx ON public.ent_ia_incident (etablissement_id, proprietaire_user_id, ouvert_le DESC);
-- Un seul incident en cours (ouvert ou validé) par conversation.
CREATE UNIQUE INDEX IF NOT EXISTS ent_ia_incident_un_actif_uniq ON public.ent_ia_incident (etablissement_id, conversation_id) WHERE etat IN ('ouvert', 'valide');

-- Journal des lectures : qui, quand, jamais ce qui a été lu. Ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_ia_incident_acces (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    incident_id       UUID NOT NULL,
    user_id           UUID NOT NULL,
    lu_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_incident_acces_fk FOREIGN KEY (etablissement_id, incident_id)
        REFERENCES public.ent_ia_incident (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_incident_acces_idx ON public.ent_ia_incident_acces (etablissement_id, incident_id, lu_le);

SELECT ent_rls_poser(ARRAY['ent_ia_incident', 'ent_ia_incident_acces']);
