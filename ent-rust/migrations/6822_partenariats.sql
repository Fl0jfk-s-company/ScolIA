-- 6822 — Partenariats et offres (associations, prestataires) : fiche publiée, inscriptions des familles, suivi.
--
-- Reprise d'usage de l'application actuelle. Distinct des activités périscolaires (6, `ent_per_*`) : ici l'offre est
-- portée par un partenaire, avec classes visées, fenêtre d'inscription, questions, engagement, validation par
-- l'établissement, suivi du paiement, réunions et créneaux. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_part_offre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    slug TEXT NOT NULL,
    titre TEXT NOT NULL CHECK (length(btrim(titre)) > 0),
    partenaire TEXT NOT NULL DEFAULT '',
    resume TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    categorie TEXT NOT NULL DEFAULT '',
    niveaux TEXT[] NOT NULL DEFAULT '{}',
    tarif TEXT NOT NULL DEFAULT '',
    contact TEXT NOT NULL DEFAULT '',
    engagement TEXT NOT NULL DEFAULT '',
    signature_requise BOOLEAN NOT NULL DEFAULT FALSE,
    questions TEXT[] NOT NULL DEFAULT '{}',
    places_max INTEGER CHECK (places_max > 0),
    ouverture_le TIMESTAMPTZ,
    cloture_le TIMESTAMPTZ,
    inscription_en_ligne BOOLEAN NOT NULL DEFAULT TRUE,
    catalogue_public BOOLEAN NOT NULL DEFAULT TRUE,
    destinataires TEXT[] NOT NULL DEFAULT '{}',
    statut TEXT NOT NULL DEFAULT 'brouillon' CHECK (statut IN ('brouillon', 'publie', 'archive')),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_part_offre_slug_uq UNIQUE (etablissement_id, slug),
    CONSTRAINT ent_part_offre_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_part_date (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    offre_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('reunion', 'creneau')),
    titre TEXT NOT NULL DEFAULT '',
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    lieu TEXT NOT NULL DEFAULT '',
    places INTEGER CHECK (places > 0),
    annule BOOLEAN NOT NULL DEFAULT FALSE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_part_date_ordre CHECK (fin > debut),
    CONSTRAINT ent_part_date_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_part_date_offre_fk FOREIGN KEY (etablissement_id, offre_id)
        REFERENCES public.ent_part_offre (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_part_date_offre_idx ON public.ent_part_date (etablissement_id, offre_id);

CREATE TABLE IF NOT EXISTS public.ent_part_inscription (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    offre_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    creneau_id UUID,
    statut TEXT NOT NULL DEFAULT 'soumise' CHECK (statut IN ('soumise', 'validee', 'refusee', 'annulee')),
    paiement TEXT NOT NULL DEFAULT 'attente' CHECK (paiement IN ('attente', 'regle', 'exonere', 'rembourse')),
    reponses TEXT[] NOT NULL DEFAULT '{}',
    engagement_le TIMESTAMPTZ,
    signature TEXT NOT NULL DEFAULT '',
    contact_email TEXT NOT NULL DEFAULT '',
    note TEXT NOT NULL DEFAULT '',
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_part_inscription_offre_fk FOREIGN KEY (etablissement_id, offre_id)
        REFERENCES public.ent_part_offre (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_part_inscription_date_fk FOREIGN KEY (etablissement_id, creneau_id)
        REFERENCES public.ent_part_date (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_part_inscription_eleve_uq
    ON public.ent_part_inscription (etablissement_id, offre_id, eleve_id) WHERE statut <> 'annulee';
CREATE INDEX IF NOT EXISTS ent_part_inscription_offre_idx ON public.ent_part_inscription (etablissement_id, offre_id);

SELECT public.ent_rls_poser(ARRAY['ent_part_offre', 'ent_part_date', 'ent_part_inscription']);

-- Courriels de suivi : rattachés à leur inscription pour être retenus si, avant l'envoi, une interdiction écarte
-- le compte qui l'a faite (D-342).
ALTER TABLE ent_accueil_public_envoi ADD COLUMN IF NOT EXISTS part_inscription_id UUID;
