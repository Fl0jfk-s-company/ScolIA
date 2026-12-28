-- 7602 — Socle 33 (visio), lot VI8 : enregistrements, élèves captés et exclus, journal propre (§12, R-VI22 à R-VI24).
CREATE TABLE IF NOT EXISTS public.ent_visio_enregistrement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    captation TEXT NOT NULL DEFAULT 'ecran_voix_hote' CHECK (captation IN ('ecran_voix_hote', 'salle_accords')),
    demarre_par UUID NOT NULL,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ,
    reference_service TEXT NOT NULL CHECK (char_length(reference_service) <= 200),
    cle_objet TEXT CHECK (cle_objet IS NULL OR char_length(cle_objet) <= 300),
    octets BIGINT CHECK (octets IS NULL OR octets >= 0),
    publie_le TIMESTAMPTZ,
    expire_le DATE NOT NULL,
    retire_le TIMESTAMPTZ,
    retire_motif_code TEXT CHECK (retire_motif_code IS NULL OR retire_motif_code IN ('retrait_accord', 'erreur', 'autre')),
    efface_le TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_visio_enreg_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_visio_enreg_publie_chk CHECK (publie_le IS NULL OR fin IS NOT NULL),
    CONSTRAINT ent_visio_enreg_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_visio_session (etablissement_id, id) ON DELETE RESTRICT
);
-- Une seule captation en cours par session.
CREATE UNIQUE INDEX IF NOT EXISTS ent_visio_enreg_en_cours_uq
    ON public.ent_visio_enregistrement (etablissement_id, session_id) WHERE fin IS NULL;
CREATE INDEX IF NOT EXISTS ent_visio_enreg_expire_idx ON public.ent_visio_enregistrement (etablissement_id, expire_le) WHERE efface_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_visio_enregistrement_eleve (
    etablissement_id UUID NOT NULL,
    enregistrement_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    -- 'capte' : accord valable au démarrage ; sinon exclu de la captation, avec la raison.
    statut TEXT NOT NULL CHECK (statut IN ('capte', 'sans_accord', 'refus', 'hors_captation')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, enregistrement_id, eleve_id),
    CONSTRAINT ent_visio_enreg_eleve_fk FOREIGN KEY (etablissement_id, enregistrement_id)
        REFERENCES public.ent_visio_enregistrement (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_visio_enregistrement_journal (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL,
    enregistrement_id UUID,
    acteur_personne_id UUID,
    action_code TEXT NOT NULL CHECK (action_code IN
        ('autorisation', 'debut', 'fin', 'publication', 'lecture', 'retrait', 'effacement', 'refus')),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_visio_enreg_journal_idx ON public.ent_visio_enregistrement_journal (etablissement_id, le DESC);

CREATE OR REPLACE FUNCTION public.ent_trg_visio_enreg_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal des enregistrements : ajout seul' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_visio_enreg_journal_ajout_seul ON public.ent_visio_enregistrement_journal;
CREATE TRIGGER ent_visio_enreg_journal_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_visio_enregistrement_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_visio_enreg_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_visio_enregistrement', 'ent_visio_enregistrement_eleve', 'ent_visio_enregistrement_journal']);
