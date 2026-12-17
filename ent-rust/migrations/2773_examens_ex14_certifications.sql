-- 2773 — Socle 38 examens, lot EX14 « certifications Pix, ASSR, ASNS, PSC1 » (`38_EXAMENS.md` ; EXA-360 à 368).
--
-- 1. `ent_exa_certification_passage` : un passage d'un élève à une certification du référentiel EX1 (`ent_exa_certification_ref`),
--    avec son résultat (réussi, échoué, absent). Un passage ne se réécrit pas : une erreur se corrige en l'annulant (motif obligatoire)
--    puis en saisissant un nouveau passage. Un élève n'a qu'**une** réussite vivante par certification.
-- 2. `ent_exa_certification_attestation` : une version d'attestation (référence d'objet du socle 7 et empreinte, jamais le contenu),
--    **uniquement** pour un passage réussi et non annulé (garde SQL).
-- Aucun score détaillé ni donnée de santé. Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ;
-- aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_certification_passage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    certification_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    passe_le DATE NOT NULL,
    resultat TEXT NOT NULL CHECK (resultat IN ('reussi', 'echoue', 'absent')),
    niveau TEXT CHECK (niveau IS NULL OR char_length(btrim(niveau)) BETWEEN 1 AND 40),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_par UUID,
    annule_le TIMESTAMPTZ,
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR char_length(btrim(motif_annulation)) BETWEEN 1 AND 300),
    CONSTRAINT ent_exa_certification_passage_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_certification_passage_annulation_chk CHECK
        ((annule_le IS NULL) = (annule_par IS NULL) AND (annule_le IS NULL) = (motif_annulation IS NULL)),
    CONSTRAINT ent_exa_certification_passage_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_certification_passage_ref_fk FOREIGN KEY (etablissement_id, certification_id)
        REFERENCES public.ent_exa_certification_ref (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_certification_passage_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_certification_passage_reussite_uq
    ON public.ent_exa_certification_passage (etablissement_id, certification_id, eleve_id) WHERE resultat = 'reussi' AND annule_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_exa_certification_passage_eleve_idx ON public.ent_exa_certification_passage (etablissement_id, eleve_id);
CREATE INDEX IF NOT EXISTS ent_exa_certification_passage_cert_idx ON public.ent_exa_certification_passage (etablissement_id, certification_id, passe_le);

CREATE TABLE IF NOT EXISTS public.ent_exa_certification_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    passage_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    fichier_ref TEXT NOT NULL CHECK (char_length(btrim(fichier_ref)) BETWEEN 1 AND 300),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    generee_par UUID NOT NULL,
    generee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_certification_attestation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_certification_attestation_version_uq UNIQUE (etablissement_id, passage_id, version),
    CONSTRAINT ent_exa_certification_attestation_fk FOREIGN KEY (etablissement_id, passage_id)
        REFERENCES public.ent_exa_certification_passage (etablissement_id, id) ON DELETE RESTRICT
);

-- Passage : jamais supprimé ; l'identité, le résultat et la date ne changent pas ; seule l'annulation s'écrit, une fois.
CREATE OR REPLACE FUNCTION public.ent_exa_certification_passage_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_certification_passage : un passage ne se supprime pas, il s''annule' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.annule_le IS NOT NULL THEN
            RAISE EXCEPTION 'ent_exa_certification_passage : un passage naît non annulé' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id
       OR NEW.certification_id IS DISTINCT FROM OLD.certification_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.passe_le IS DISTINCT FROM OLD.passe_le OR NEW.resultat IS DISTINCT FROM OLD.resultat OR NEW.niveau IS DISTINCT FROM OLD.niveau
       OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.saisi_le IS DISTINCT FROM OLD.saisi_le
       OR (OLD.annule_le IS NOT NULL AND (NEW.annule_le IS DISTINCT FROM OLD.annule_le OR NEW.annule_par IS DISTINCT FROM OLD.annule_par
                                          OR NEW.motif_annulation IS DISTINCT FROM OLD.motif_annulation)) THEN
        RAISE EXCEPTION 'ent_exa_certification_passage : un passage ne se réécrit pas, il s''annule une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_certification_passage_garde_trg ON public.ent_exa_certification_passage;
CREATE TRIGGER ent_exa_certification_passage_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_certification_passage
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_certification_passage_garde();

-- Attestation : ajout seul, et seulement pour une réussite enregistrée et non annulée.
CREATE OR REPLACE FUNCTION public.ent_exa_certification_attestation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_ok BOOLEAN;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_certification_attestation : une attestation ne change pas, une nouvelle version s''ajoute' USING ERRCODE = '23514';
    END IF;
    SELECT p.resultat = 'reussi' AND p.annule_le IS NULL INTO v_ok
      FROM public.ent_exa_certification_passage p WHERE p.etablissement_id = NEW.etablissement_id AND p.id = NEW.passage_id;
    IF v_ok IS DISTINCT FROM true THEN
        RAISE EXCEPTION 'ent_exa_certification_attestation : aucune réussite enregistrée pour ce passage' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_certification_attestation_garde_trg ON public.ent_exa_certification_attestation;
CREATE TRIGGER ent_exa_certification_attestation_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_certification_attestation
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_certification_attestation_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_certification_passage', 'ent_exa_certification_attestation']);
