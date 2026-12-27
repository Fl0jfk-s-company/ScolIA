-- 7590 — Socle 33 (visio), lots VI1 (fin) et VI2 : classe virtuelle, modération, chat éphémère, appels, invités.
-- Conception : docs/socles/33_VISIO.md §17, §18, §30. Additive et rejouable. Aucune colonne JSON, tableau ni BYTEA.

-- Contexte « essai » : salle d'essai personnelle (VIS-252), sans autre participant.
ALTER TABLE public.ent_visio_salle DROP CONSTRAINT IF EXISTS ent_visio_salle_contexte_chk;
ALTER TABLE public.ent_visio_salle ADD CONSTRAINT ent_visio_salle_contexte_chk CHECK (contexte IN
    ('seance', 'rdv', 'reunion', 'conseil', 'instance', 'fil', 'permanence', 'continuite', 'essai'));

ALTER TABLE public.ent_visio_session ADD COLUMN IF NOT EXISTS verrouillee BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_visio_session ADD COLUMN IF NOT EXISTS chat_ouvert BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_visio_session ADD COLUMN IF NOT EXISTS micros_verrouilles BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_visio_session ADD COLUMN IF NOT EXISTS cameras_verrouillees BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE public.ent_visio_participation ADD COLUMN IF NOT EXISTS qualite TEXT;
ALTER TABLE public.ent_visio_participation ADD COLUMN IF NOT EXISTS parole_retiree BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_visio_participation ADD COLUMN IF NOT EXISTS partage_autorise BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_visio_participation ADD COLUMN IF NOT EXISTS main_levee_le TIMESTAMPTZ;
ALTER TABLE public.ent_visio_participation DROP CONSTRAINT IF EXISTS ent_visio_participation_qualite_chk;
ALTER TABLE public.ent_visio_participation ADD CONSTRAINT ent_visio_participation_qualite_chk CHECK (qualite IS NULL OR qualite IN
    ('personnel', 'eleve', 'eleve_majeur', 'parent', 'parent_sans_compte', 'exterieur'));

-- Invités : la personne du cœur quand elle est connue (parent sans compte), le code envoyé à son adresse (empreinte seule),
-- le nombre d'essais, et la marque « interprète » (VIS-257).
ALTER TABLE public.ent_visio_invite ADD COLUMN IF NOT EXISTS personne_id UUID;
ALTER TABLE public.ent_visio_invite ADD COLUMN IF NOT EXISTS code_empreinte TEXT;
ALTER TABLE public.ent_visio_invite ADD COLUMN IF NOT EXISTS essais SMALLINT NOT NULL DEFAULT 0;
ALTER TABLE public.ent_visio_invite ADD COLUMN IF NOT EXISTS interprete BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_visio_invite ADD COLUMN IF NOT EXISTS verifie_le TIMESTAMPTZ;
ALTER TABLE public.ent_visio_invite DROP CONSTRAINT IF EXISTS ent_visio_invite_essais_chk;
ALTER TABLE public.ent_visio_invite ADD CONSTRAINT ent_visio_invite_essais_chk CHECK (essais BETWEEN 0 AND 5);

ALTER TABLE public.ent_visio_journal DROP CONSTRAINT IF EXISTS ent_visio_journal_action_chk;
ALTER TABLE public.ent_visio_journal ADD CONSTRAINT ent_visio_journal_action_chk CHECK (action_code IN
    ('salle_creee', 'session_ouverte', 'session_fermee', 'entree', 'sortie', 'admission', 'exclusion',
     'signalement', 'double_connexion', 'invitation', 'invitation_revoquee', 'jeton_refuse',
     'refus', 'moderation', 'appel', 'prolongation', 'sous_groupes', 'presence', 'distance'));

-- Chat, réactions et messages à toute la salle : éphémères (R-VI17), effacés à la fermeture sauf chat de réunion conservé.
CREATE TABLE IF NOT EXISTS public.ent_visio_message (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id      UUID NOT NULL,
    session_id            UUID NOT NULL,
    auteur_personne_id    UUID,
    invite_id             UUID,
    destinataire_id       UUID,
    nature                TEXT NOT NULL,
    texte                 TEXT NOT NULL,
    le                    TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_visio_message_nature_chk CHECK (nature IN ('message', 'reaction', 'annonce')),
    CONSTRAINT ent_visio_message_texte_chk CHECK (char_length(texte) BETWEEN 1 AND 500),
    CONSTRAINT ent_visio_message_auteur_chk CHECK ((auteur_personne_id IS NOT NULL) <> (invite_id IS NOT NULL)),
    CONSTRAINT ent_visio_message_session_fkey FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_message_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_visio_message_idx ON public.ent_visio_message (etablissement_id, session_id, le);

CREATE TABLE IF NOT EXISTS public.ent_visio_signalement (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id    UUID NOT NULL,
    session_id          UUID NOT NULL,
    auteur_personne_id  UUID NOT NULL,
    motif_code          TEXT NOT NULL,
    le                  TIMESTAMPTZ NOT NULL,
    traite_par          UUID,
    CONSTRAINT ent_visio_signalement_motif_chk CHECK (motif_code IN ('intrus', 'captation', 'propos', 'autre')),
    CONSTRAINT ent_visio_signalement_session_fkey FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_signalement_etab_id_uniq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_visio_charte_lecture (
    etablissement_id  UUID NOT NULL,
    personne_id       UUID NOT NULL,
    annee             INTEGER NOT NULL,
    lu_le             TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (etablissement_id, personne_id, annee)
);

-- Appels entre personnels depuis une conversation (VIS-110 à 114).
CREATE TABLE IF NOT EXISTS public.ent_visio_appel (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    session_id        UUID NOT NULL,
    conversation_id   UUID NOT NULL,
    lance_par         UUID NOT NULL,
    le                TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_visio_appel_session_fkey FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_visio_appel_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_visio_appel_session_uniq UNIQUE (etablissement_id, session_id)
);
CREATE TABLE IF NOT EXISTS public.ent_visio_appel_destinataire (
    etablissement_id  UUID NOT NULL,
    appel_id          UUID NOT NULL,
    personne_id       UUID NOT NULL,
    reponse           TEXT,
    repondu_le        TIMESTAMPTZ,
    PRIMARY KEY (etablissement_id, appel_id, personne_id),
    CONSTRAINT ent_visio_appel_destinataire_reponse_chk CHECK (reponse IS NULL OR reponse IN ('accepte', 'refuse')),
    CONSTRAINT ent_visio_appel_destinataire_fkey FOREIGN KEY (etablissement_id, appel_id)
        REFERENCES public.ent_visio_appel (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_visio_message', 'ent_visio_signalement', 'ent_visio_charte_lecture',
                           'ent_visio_appel', 'ent_visio_appel_destinataire']);
