-- 2290 — Socle 12, lot AS7a : retards, billets d'entrée numérotés, retards en lot. Réf. : 12_ASSIDUITE.md §11, §22.5,
-- AS-141 à AS-145, AS-148, AS-149, R-AS7. Additive et rejouable ; RLS posée.
--
-- - `ent_asd_compteur` : compteur par établissement et année scolaire (numéro du billet d'entrée, E3). Incrémenté dans la
--   transaction qui pose le retard ; jamais décrémenté (un billet annulé garde son numéro).
-- - `ent_asd_retard_lot` : un retard de transport collectif (car en retard), déclaré une fois pour tous les élèves de la ligne.
-- - `ent_asd_retard` : un retard d'un élève un jour donné, avec ses minutes et son motif codé (liste courte). Un retard d'un
--   lot ne compte pas (`compte = false`), n'a pas de billet. Ajout seul : seule l'annulation motivée (une fois) se pose.

CREATE TABLE IF NOT EXISTS public.ent_asd_compteur (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('billet')),
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    valeur INTEGER NOT NULL DEFAULT 0 CHECK (valeur >= 0),
    PRIMARY KEY (etablissement_id, nature, annee_scolaire)
);

CREATE TABLE IF NOT EXISTS public.ent_asd_retard_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    jour DATE NOT NULL,
    motif_code TEXT NOT NULL CHECK (motif_code = 'transport'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 80 AND libelle !~ '[\r\n]'),
    nb_eleves INTEGER NOT NULL CHECK (nb_eleves BETWEEN 1 AND 300),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_asd_retard_lot_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_asd_retard_lot_jour_idx ON public.ent_asd_retard_lot (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_asd_retard (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    jour DATE NOT NULL,
    arrivee_heure TIME NOT NULL,
    minutes INTEGER NOT NULL CHECK (minutes BETWEEN 1 AND 600),
    motif_code TEXT NOT NULL CHECK (motif_code IN ('transport', 'rendez_vous', 'panne', 'personnel', 'autre')),
    lot_id UUID,
    billet_annee TEXT CHECK (billet_annee IS NULL OR billet_annee ~ '^[0-9]{4}-[0-9]{4}$'),
    billet_numero INTEGER CHECK (billet_numero IS NULL OR billet_numero >= 1),
    compte BOOLEAN NOT NULL DEFAULT true,
    lignes_corrigees INTEGER NOT NULL DEFAULT 0 CHECK (lignes_corrigees BETWEEN 0 AND 20),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_par UUID,
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR char_length(btrim(annule_motif)) BETWEEN 1 AND 200),
    CONSTRAINT ent_asd_retard_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_asd_retard_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_asd_retard_lot (etablissement_id, id) ON DELETE RESTRICT,
    -- Un retard de lot : hors compteur, sans billet. Un billet : numéro et année ensemble, jamais en lot.
    CONSTRAINT ent_asd_retard_lot_ck CHECK (lot_id IS NULL OR (compte = false AND billet_numero IS NULL AND billet_annee IS NULL)),
    CONSTRAINT ent_asd_retard_billet_ck CHECK ((billet_numero IS NULL) = (billet_annee IS NULL)),
    CONSTRAINT ent_asd_retard_annule_ck CHECK (
        (annule_le IS NULL AND annule_par IS NULL AND annule_motif IS NULL)
        OR (annule_le IS NOT NULL AND annule_par IS NOT NULL AND annule_motif IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_asd_retard_billet_uq
    ON public.ent_asd_retard (etablissement_id, billet_annee, billet_numero) WHERE billet_numero IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_asd_retard_eleve_idx ON public.ent_asd_retard (etablissement_id, eleve_id, jour);
CREATE INDEX IF NOT EXISTS ent_asd_retard_jour_idx ON public.ent_asd_retard (etablissement_id, jour);

-- Ni suppression, ni changement du retard ; seule l'annulation motivée (une fois) se pose.
CREATE OR REPLACE FUNCTION public.ent_asd_retard_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_asd_retard : un retard ne s''efface pas (annulez-le avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.jour IS DISTINCT FROM OLD.jour
       OR NEW.arrivee_heure IS DISTINCT FROM OLD.arrivee_heure OR NEW.minutes IS DISTINCT FROM OLD.minutes
       OR NEW.motif_code IS DISTINCT FROM OLD.motif_code OR NEW.lot_id IS DISTINCT FROM OLD.lot_id
       OR NEW.billet_annee IS DISTINCT FROM OLD.billet_annee OR NEW.billet_numero IS DISTINCT FROM OLD.billet_numero
       OR NEW.compte IS DISTINCT FROM OLD.compte OR NEW.lignes_corrigees IS DISTINCT FROM OLD.lignes_corrigees
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_asd_retard : le retard ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.annule_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_asd_retard : un retard annulé ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_asd_retard_garde ON public.ent_asd_retard;
CREATE TRIGGER ent_asd_retard_garde BEFORE UPDATE OR DELETE ON public.ent_asd_retard
    FOR EACH ROW EXECUTE FUNCTION public.ent_asd_retard_garde();

SELECT ent_rls_poser(ARRAY['ent_asd_compteur', 'ent_asd_retard_lot', 'ent_asd_retard']);
