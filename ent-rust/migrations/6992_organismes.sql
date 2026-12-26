-- 6992 — Socle 4 (dossier administratif), lot A6 : organismes tiers (service gardien, collectivité, employeur,
-- association, mutuelle…) et leurs personnes de contact (`docs/socles/04_ADMINISTRATIF.md` §8.2, ADM-11).
-- Relie enfin `ent_fin_compte.organisme_id` (réservé par 522) à sa table. Écart à la conception : l'adresse de
-- l'organisme est un texte (et non `adresse_id`), la saisie structurée des adresses restant propre aux foyers.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_organisme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type TEXT NOT NULL CHECK (type IN
        ('ase', 'collectivite', 'employeur', 'association', 'mutuelle_assurance', 'etablissement_scolaire', 'autre')),
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 200),
    siret TEXT CHECK (siret IS NULL OR siret ~ '^[0-9]{14}$'),
    adresse TEXT CHECK (adresse IS NULL OR length(adresse) <= 500),
    email TEXT CHECK (email IS NULL OR length(email) <= 254),
    telephone TEXT CHECK (telephone IS NULL OR length(telephone) <= 40),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_organisme_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_organisme_nom_idx ON public.ent_organisme (etablissement_id, lower(nom));

CREATE TABLE IF NOT EXISTS public.ent_organisme_contact (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    organisme_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    fonction TEXT CHECK (fonction IS NULL OR length(fonction) <= 80),
    du DATE NOT NULL,
    au DATE,
    cree_par UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_organisme_contact_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_organisme_contact_organisme_fk FOREIGN KEY (etablissement_id, organisme_id)
        REFERENCES public.ent_organisme (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_organisme_contact_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_organisme_contact_ouvert_uq
    ON public.ent_organisme_contact (etablissement_id, organisme_id, personne_id) WHERE au IS NULL;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_fin_compte_organisme_fk') THEN
        ALTER TABLE public.ent_fin_compte ADD CONSTRAINT ent_fin_compte_organisme_fk
            FOREIGN KEY (etablissement_id, organisme_id) REFERENCES public.ent_organisme (etablissement_id, id);
    END IF;
END $$;

SELECT ent_rls_poser(ARRAY['ent_organisme', 'ent_organisme_contact']);
