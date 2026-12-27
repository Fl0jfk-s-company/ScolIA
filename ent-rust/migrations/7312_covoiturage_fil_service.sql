-- 7312 — Socle 43, PS10 : covoiturage entre familles (avec consentement, sans adresse) et fil d'information des
-- services périscolaire et transports. Additive et rejouable ; RLS par `ent_rls_poser`.
--
-- La zone est un nom de quartier ou de commune (sans chiffre : ni numéro de rue ni code postal). Les noms des deux
-- familles ne sont montrés qu'après l'accord de celle qui a publié l'annonce ; aucun élève n'est désigné.

CREATE TABLE IF NOT EXISTS public.ent_covoit_annonce (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('propose', 'cherche')),
    sens TEXT NOT NULL CHECK (sens IN ('aller', 'retour', 'aller_retour')),
    jours SMALLINT[] NOT NULL CHECK (cardinality(jours) BETWEEN 1 AND 7 AND jours <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[]),
    zone TEXT NOT NULL CHECK (length(btrim(zone)) BETWEEN 2 AND 60 AND zone !~ '[0-9]'),
    places SMALLINT NOT NULL DEFAULT 1 CHECK (places BETWEEN 1 AND 8),
    consenti_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retiree_le TIMESTAMPTZ,
    CONSTRAINT ent_covoit_annonce_uq UNIQUE (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_covoit_annonce_active_uq
    ON public.ent_covoit_annonce (etablissement_id, user_id) WHERE retiree_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_covoit_contact (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annonce_id UUID NOT NULL,
    demandeur_user_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'demande' CHECK (etat IN ('demande', 'accepte', 'refuse')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    repondu_le TIMESTAMPTZ,
    CONSTRAINT ent_covoit_contact_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_covoit_contact_paire_uq UNIQUE (etablissement_id, annonce_id, demandeur_user_id),
    CONSTRAINT ent_covoit_contact_annonce_fk FOREIGN KEY (etablissement_id, annonce_id)
        REFERENCES public.ent_covoit_annonce (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_service_info (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    service TEXT NOT NULL CHECK (service IN ('periscolaire', 'transport')),
    titre TEXT NOT NULL CHECK (length(btrim(titre)) BETWEEN 1 AND 120),
    corps TEXT NOT NULL CHECK (length(btrim(corps)) BETWEEN 1 AND 2000),
    jusquau DATE NOT NULL,
    retiree_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_service_info_uq UNIQUE (etablissement_id, id)
);

SELECT public.ent_rls_poser(ARRAY['ent_covoit_annonce', 'ent_covoit_contact', 'ent_service_info']);
