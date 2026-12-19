-- 2606 — Socle 30 (assistant IA), lot CH5a : conversations de l'assistant et leurs messages.
--
-- Une conversation appartient à **une personne** (lecture réservée au propriétaire, filtre posé par le dépôt `ia_conversations.rs` en plus
-- de la RLS d'établissement : la direction ne lit pas, T22). Elle porte sur au plus un élève (R-CH8) : changer d'élève ouvre une autre
-- conversation. Les textes (titre, messages) sont scellés par `champs_chiffres.rs` ; aucun texte en clair, aucun JSON, aucun tableau,
-- aucun BYTEA (D-036). Effacement à `effacer_apres` (= création + conservation de l'établissement) : le dépôt ignore une ligne échue et la
-- supprime à l'accès suivant, y compris après une restauration (E9 : les échéances sont réappliquées, rien n'est « neutralisé »).
-- Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_conversation (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    user_id            UUID NOT NULL,
    eleve_id           UUID,                         -- NULL : conversation générale
    titre_scelle       TEXT NOT NULL DEFAULT '',
    nb_messages        INTEGER NOT NULL DEFAULT 0,
    effacer_apres      TIMESTAMPTZ NOT NULL,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_conversation_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ia_conversation_nb_chk CHECK (nb_messages BETWEEN 0 AND 200),
    CONSTRAINT ent_ia_conversation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_ia_conversation_user_idx
    ON public.ent_ia_conversation (etablissement_id, user_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS ent_ia_conversation_echeance_idx
    ON public.ent_ia_conversation (etablissement_id, effacer_apres);

CREATE TABLE IF NOT EXISTS public.ent_ia_message (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id   UUID NOT NULL,
    conversation_id    UUID NOT NULL,
    rang               INTEGER NOT NULL,
    auteur             TEXT NOT NULL,                -- 'personne' | 'assistant'
    texte_scelle       TEXT NOT NULL,
    intention_code     TEXT,                         -- code d'intention déterministe, jamais un contenu
    avec_modele        BOOLEAN NOT NULL DEFAULT false,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_message_conversation_fk FOREIGN KEY (etablissement_id, conversation_id)
        REFERENCES public.ent_ia_conversation (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_ia_message_rang_uniq UNIQUE (conversation_id, rang),
    CONSTRAINT ent_ia_message_auteur_chk CHECK (auteur IN ('personne', 'assistant')),
    CONSTRAINT ent_ia_message_rang_chk CHECK (rang BETWEEN 1 AND 200),
    CONSTRAINT ent_ia_message_intention_chk CHECK (intention_code IS NULL OR intention_code ~ '^[a-z][a-z0-9_.]{1,79}$')
);

SELECT ent_rls_poser(ARRAY['ent_ia_conversation', 'ent_ia_message']);
