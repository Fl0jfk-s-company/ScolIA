-- 2606 — Socle 30 (assistant IA), lot CH5a : conversations de l'assistant et leurs messages.
--
-- Conception : LOTS_IA_FICHES_CODE CH5a. Une conversation appartient à **une personne** : seule elle la lit (le dépôt filtre sur le propriétaire ;
-- la direction ne lit jamais le contenu, R-CH12). Titre et texte des messages sont **scellés** (`champs_chiffres.rs`). Effacement à l'échéance
-- `effacer_apres` (durée de conservation de l'établissement, 30 jours au plus) par une routine du dépôt rejouée au démarrage.
-- Aucune colonne JSON, aucun tableau, aucun BYTEA. Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_conversation (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id      UUID NOT NULL,
    proprietaire_user_id  UUID NOT NULL,
    eleve_id              UUID,
    titre                 TEXT NOT NULL DEFAULT '',
    cree_le               TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le                TIMESTAMPTZ NOT NULL DEFAULT now(),
    effacer_apres         TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_ia_conversation_echeance_chk CHECK (effacer_apres > cree_le AND effacer_apres <= cree_le + interval '30 days'),
    CONSTRAINT ent_ia_conversation_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_conversation_proprio_idx ON public.ent_ia_conversation (etablissement_id, proprietaire_user_id, maj_le DESC);
CREATE INDEX IF NOT EXISTS ent_ia_conversation_echeance_idx ON public.ent_ia_conversation (effacer_apres);

CREATE TABLE IF NOT EXISTS public.ent_ia_message (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    conversation_id   UUID NOT NULL,
    rang              INTEGER NOT NULL,
    auteur            TEXT NOT NULL,
    contenu           TEXT NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Vrai seulement pour un tour traité par le modèle : seul celui-là peut lui être renvoyé (jamais une réponse déterministe ni un refus).
    au_modele         BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT ent_ia_message_auteur_chk CHECK (auteur IN ('personne', 'assistant')),
    CONSTRAINT ent_ia_message_rang_chk CHECK (rang >= 1),
    CONSTRAINT ent_ia_message_fk FOREIGN KEY (etablissement_id, conversation_id)
        REFERENCES public.ent_ia_conversation (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_ia_message_rang_uniq UNIQUE (etablissement_id, conversation_id, rang),
    CONSTRAINT ent_ia_message_etab_id_uniq UNIQUE (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_ia_conversation', 'ent_ia_message']);
