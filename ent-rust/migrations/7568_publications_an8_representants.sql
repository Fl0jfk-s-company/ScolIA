-- Socle 17, lot AN8 : représentants de parents et associations (diffusion sans validation de fond, suspension motivée
-- pour les seules limites légales, RG-3 / D111-9), informations de partenaires (saisies par la direction ou le
-- secrétariat, validées).

-- Qui peut écrire au titre des parents : mandat tenu par la direction (le socle 46 le fournira plus tard).
CREATE TABLE IF NOT EXISTS public.ent_pub_mandat (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    user_id          UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    type             TEXT NOT NULL,
    classe_id        UUID,
    organisation     TEXT NOT NULL,
    accorde_par      UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le        TIMESTAMPTZ,
    CONSTRAINT ent_pub_mandat_type_chk CHECK (type IN ('representant_classe', 'bureau_association')),
    CONSTRAINT ent_pub_mandat_classe_chk CHECK ((type = 'representant_classe') = (classe_id IS NOT NULL)),
    CONSTRAINT ent_pub_mandat_orga_chk CHECK (char_length(btrim(organisation)) BETWEEN 1 AND 80),
    CONSTRAINT ent_pub_mandat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pub_mandat_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_pub_mandat_user_idx ON public.ent_pub_mandat (etablissement_id, user_id) WHERE retire_le IS NULL;

-- Le mandat au titre duquel une publication de représentants a été écrite.
CREATE TABLE IF NOT EXISTS public.ent_pub_signature_mandat (
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL,
    mandat_id        UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, publication_id),
    CONSTRAINT ent_pub_signature_mandat_pub_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_pub_signature_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_pub_mandat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_pub_partenaire (
    etablissement_id    UUID NOT NULL,
    publication_id      UUID NOT NULL,
    nom                 TEXT NOT NULL,
    offre_commerciale   BOOLEAN NOT NULL DEFAULT false,
    avantage_collectif  BOOLEAN NOT NULL DEFAULT false,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, publication_id),
    CONSTRAINT ent_pub_partenaire_nom_chk CHECK (char_length(btrim(nom)) BETWEEN 1 AND 80),
    -- Neutralité commerciale (RG-5) : une offre n'existe que comme avantage collectif décidé par la direction.
    CONSTRAINT ent_pub_partenaire_commercial_chk CHECK (NOT offre_commerciale OR avantage_collectif),
    CONSTRAINT ent_pub_partenaire_pub_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_pub_suspension (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    publication_id      UUID NOT NULL,
    limite              TEXT NOT NULL,
    motif               TEXT NOT NULL,
    suspendue_par       UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    autorite_saisie_le  DATE,
    levee_le            TIMESTAMPTZ,
    maintenue_le        TIMESTAMPTZ,
    CONSTRAINT ent_pub_suspension_limite_chk CHECK (limite IN
        ('injure', 'diffamation', 'vie_privee', 'commercial', 'politique', 'laicite')),
    CONSTRAINT ent_pub_suspension_motif_chk CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300),
    CONSTRAINT ent_pub_suspension_pub_fk FOREIGN KEY (etablissement_id, publication_id)
        REFERENCES public.ent_pub_publication (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_pub_suspension_pub_idx ON public.ent_pub_suspension (etablissement_id, publication_id);

-- Suspendue : non levée, sauf si l'autorité académique, saisie, n'a pas répondu en 7 jours (la diffusion reprend).
CREATE OR REPLACE FUNCTION public.ent_pub_est_suspendue(p_etab UUID, p_pub UUID) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (
        SELECT 1 FROM public.ent_pub_suspension s
         WHERE s.etablissement_id = p_etab AND s.publication_id = p_pub AND s.levee_le IS NULL
           AND (s.maintenue_le IS NOT NULL OR s.autorite_saisie_le IS NULL
                OR s.autorite_saisie_le + 7 > public.ent_aujourdhui_etab(p_etab)))
$$;

-- Une information de partenaire ne part jamais sans un second regard.
CREATE OR REPLACE FUNCTION public.ent_trg_pub_partenaire_valide() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.nature = 'partenaire' AND NEW.statut IN ('publiee', 'programmee') AND NEW.valide_par_user_id IS NULL THEN
        RAISE EXCEPTION 'publication : une information de partenaire se valide avant de partir'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_pub_partenaire_valide ON public.ent_pub_publication;
CREATE TRIGGER ent_pub_partenaire_valide
    BEFORE UPDATE ON public.ent_pub_publication
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pub_partenaire_valide();

ALTER TABLE ent_pub_journal DROP CONSTRAINT IF EXISTS ent_pub_journal_acte_chk;
ALTER TABLE ent_pub_journal ADD CONSTRAINT ent_pub_journal_acte_chk CHECK (acte IN
    ('creee', 'modifiee', 'apercu', 'publiee', 'retiree', 'lue',
     'soumise', 'validee', 'renvoyee', 'programmee', 'programmation_annulee', 'reconfirmation_requise',
     'expiree', 'epinglee', 'desepinglee', 'affichage_regle', 'corrigee',
     'suivi_regle', 'relancee', 'preuve_exportee',
     'modifiee_par_valideur', 'accord_auteur', 'avis_retrait',
     'suspendue', 'suspension_levee', 'suspension_maintenue', 'autorite_saisie', 'ecran_marquee', 'ecran_retiree'));

SELECT ent_rls_poser(ARRAY['ent_pub_mandat', 'ent_pub_signature_mandat', 'ent_pub_partenaire', 'ent_pub_suspension']);
