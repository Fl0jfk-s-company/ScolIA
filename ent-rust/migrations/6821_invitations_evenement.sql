-- 6821 — Invitations à un événement avec réponse sans compte (remise de diplômes, soirée, cérémonie).
--
-- Reprise d'usage de l'application actuelle : un événement publié à une adresse publique, une liste d'invités
-- (élèves ou saisie libre), une identification par 2 critères sur 3 (prénom, nom, date de naissance), une réponse
-- oui/non avec le nombre de personnes, un courriel de confirmation (file `ent_accueil_public_envoi`, 6471).
-- Aucun lien secret : une réponse déjà donnée ne se modifie qu'avec la même adresse. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_inv_evenement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    slug TEXT NOT NULL,
    titre TEXT NOT NULL CHECK (length(btrim(titre)) > 0),
    introduction TEXT NOT NULL DEFAULT '',
    theme TEXT NOT NULL DEFAULT 'neutre' CHECK (theme IN ('neutre', 'remise_diplome')),
    lieu TEXT NOT NULL DEFAULT '',
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    cloture_le TIMESTAMPTZ,
    statut TEXT NOT NULL DEFAULT 'brouillon' CHECK (statut IN ('brouillon', 'publie', 'clos')),
    places_max INTEGER CHECK (places_max > 0),
    personnes_max INTEGER NOT NULL DEFAULT 4 CHECK (personnes_max BETWEEN 1 AND 20),
    liste_obligatoire BOOLEAN NOT NULL DEFAULT TRUE,
    destinataires TEXT[] NOT NULL DEFAULT '{}',
    conservation_mois INTEGER NOT NULL DEFAULT 6 CHECK (conservation_mois BETWEEN 1 AND 60),
    cree_par_personne_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inv_evenement_dates CHECK (fin > debut),
    CONSTRAINT ent_inv_evenement_slug_uq UNIQUE (etablissement_id, slug),
    CONSTRAINT ent_inv_evenement_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_inv_invite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evenement_id UUID NOT NULL,
    eleve_id UUID,
    prenom TEXT NOT NULL,
    nom TEXT NOT NULL,
    classe TEXT NOT NULL DEFAULT '',
    naissance DATE,
    CONSTRAINT ent_inv_invite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_inv_invite_evenement_fk FOREIGN KEY (etablissement_id, evenement_id)
        REFERENCES public.ent_inv_evenement (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_inv_invite_eleve_uq
    ON public.ent_inv_invite (etablissement_id, evenement_id, eleve_id) WHERE eleve_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_inv_invite_evenement_idx ON public.ent_inv_invite (etablissement_id, evenement_id);

CREATE TABLE IF NOT EXISTS public.ent_inv_reponse (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evenement_id UUID NOT NULL,
    invite_id UUID,
    prenom TEXT NOT NULL,
    nom TEXT NOT NULL,
    email TEXT NOT NULL DEFAULT '',
    presence BOOLEAN NOT NULL,
    personnes INTEGER NOT NULL CHECK (personnes BETWEEN 0 AND 20),
    origine TEXT NOT NULL DEFAULT 'web' CHECK (origine IN ('web', 'equipe')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inv_reponse_evenement_fk FOREIGN KEY (etablissement_id, evenement_id)
        REFERENCES public.ent_inv_evenement (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_inv_reponse_invite_fk FOREIGN KEY (etablissement_id, invite_id)
        REFERENCES public.ent_inv_invite (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_inv_reponse_invite_uq
    ON public.ent_inv_reponse (etablissement_id, evenement_id, invite_id) WHERE invite_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_inv_reponse_evenement_idx ON public.ent_inv_reponse (etablissement_id, evenement_id);

SELECT public.ent_rls_poser(ARRAY['ent_inv_evenement', 'ent_inv_invite', 'ent_inv_reponse']);
