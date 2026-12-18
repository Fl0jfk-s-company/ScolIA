-- 2768 — Socle 38 examens, lot EX9 « fraude présumée » (`38_EXAMENS.md` §11.6 ; EXA-230 à 233, R-EX24, R-EX22).
--
-- 1. `ent_exa_fraude` : un constat de fraude présumée rattaché à une salle de l'épreuve (donc à une surveillance EX4) et à un
--    candidat placé dans cette salle. États : constaté → rapporté → clos. **Aucun état « sanctionné »** : le système ne propose
--    ni n'applique de sanction (R-EX24) ; la direction consigne sa décision humaine à la clôture. Un rapport de transmission ne
--    dit jamais qu'un fichier a été transmis : on garde la référence du rapport et la **déclaration** de transmission (R-EX22).
-- 2. `ent_exa_fraude_temoin` : les témoins (personnel). Jamais visibles des familles ni des élèves.
-- 3. `ent_exa_fraude_signature` : contresignature (ou refus mentionné) des autres surveillants de la salle sur le procès-verbal.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_fraude (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    salle_epreuve_id UUID NOT NULL,
    candidat_id UUID NOT NULL,
    incident_id UUID,
    constat TEXT NOT NULL CHECK (char_length(btrim(constat)) BETWEEN 1 AND 1500),
    pieces_saisies TEXT CHECK (pieces_saisies IS NULL OR char_length(btrim(pieces_saisies)) BETWEEN 1 AND 600),
    etat TEXT NOT NULL DEFAULT 'constate' CHECK (etat IN ('constate', 'rapporte', 'clos')),
    note_suspendue BOOLEAN NOT NULL DEFAULT false,
    declare_par UUID NOT NULL,
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    rapport_ref TEXT CHECK (rapport_ref IS NULL OR char_length(btrim(rapport_ref)) BETWEEN 1 AND 300),
    rapport_empreinte TEXT CHECK (rapport_empreinte IS NULL OR rapport_empreinte ~ '^[0-9a-f]{64}$'),
    rapporte_par UUID,
    rapporte_le TIMESTAMPTZ,
    transmission_declaree_par UUID,
    transmission_declaree_le TIMESTAMPTZ,
    decision TEXT CHECK (decision IS NULL OR decision IN ('maintien', 'annulation_epreuve', 'procedure_disciplinaire', 'sans_suite')),
    decision_motif TEXT CHECK (decision_motif IS NULL OR char_length(btrim(decision_motif)) BETWEEN 1 AND 600),
    clos_par UUID,
    clos_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_fraude_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_fraude_rapport_chk CHECK (
        (rapport_ref IS NULL) = (rapport_empreinte IS NULL) AND (rapport_ref IS NULL) = (rapporte_le IS NULL) AND (rapporte_le IS NULL) = (rapporte_par IS NULL)),
    CONSTRAINT ent_exa_fraude_transmission_chk CHECK ((transmission_declaree_le IS NULL) = (transmission_declaree_par IS NULL)),
    CONSTRAINT ent_exa_fraude_etat_chk CHECK (
        (etat = 'constate' AND rapporte_le IS NULL AND clos_le IS NULL)
        OR (etat = 'rapporte' AND rapporte_le IS NOT NULL AND clos_le IS NULL)
        OR (etat = 'clos' AND rapporte_le IS NOT NULL AND clos_le IS NOT NULL AND decision IS NOT NULL AND decision_motif IS NOT NULL AND clos_par IS NOT NULL)),
    CONSTRAINT ent_exa_fraude_decision_chk CHECK ((decision IS NULL) = (clos_le IS NULL)),
    CONSTRAINT ent_exa_fraude_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_fraude_salle_fk FOREIGN KEY (etablissement_id, salle_epreuve_id)
        REFERENCES public.ent_exa_salle (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_fraude_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_fraude_incident_fk FOREIGN KEY (etablissement_id, incident_id)
        REFERENCES public.ent_exa_incident (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_fraude_epreuve_idx ON public.ent_exa_fraude (etablissement_id, epreuve_id, declare_le);

CREATE TABLE IF NOT EXISTS public.ent_exa_fraude_temoin (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fraude_id UUID NOT NULL,
    user_id UUID NOT NULL,
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_fraude_temoin_uq UNIQUE (etablissement_id, fraude_id, user_id),
    CONSTRAINT ent_exa_fraude_temoin_fk FOREIGN KEY (etablissement_id, fraude_id)
        REFERENCES public.ent_exa_fraude (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_fraude_signature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fraude_id UUID NOT NULL,
    user_id UUID NOT NULL,
    refus BOOLEAN NOT NULL DEFAULT false,
    observation TEXT CHECK (observation IS NULL OR char_length(btrim(observation)) BETWEEN 1 AND 400),
    signe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_fraude_signature_uq UNIQUE (etablissement_id, fraude_id, user_id),
    CONSTRAINT ent_exa_fraude_signature_fk FOREIGN KEY (etablissement_id, fraude_id)
        REFERENCES public.ent_exa_fraude (etablissement_id, id) ON DELETE RESTRICT
);

-- Fraude : les faits constatés ne changent jamais ; l'état avance constaté → rapporté → clos, sans saut ; jamais supprimée.
-- Le candidat doit être placé dans la salle visée (la salle de l'épreuve, donc une surveillance existante).
CREATE OR REPLACE FUNCTION public.ent_exa_fraude_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_ok BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_fraude : une fraude présumée ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT EXISTS (SELECT 1 FROM public.ent_exa_place p
                         JOIN public.ent_exa_salle s ON s.etablissement_id = p.etablissement_id AND s.id = p.salle_epreuve_id
                        WHERE p.etablissement_id = NEW.etablissement_id AND p.candidat_id = NEW.candidat_id
                          AND p.salle_epreuve_id = NEW.salle_epreuve_id AND s.epreuve_id = NEW.epreuve_id)
          INTO v_ok;
        IF NOT v_ok THEN
            RAISE EXCEPTION 'ent_exa_fraude : le candidat n''est pas placé dans cette salle de cette épreuve' USING ERRCODE = '23514';
        END IF;
        IF NEW.etat <> 'constate' THEN
            RAISE EXCEPTION 'ent_exa_fraude : une fraude naît constatée' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id
       OR NEW.salle_epreuve_id IS DISTINCT FROM OLD.salle_epreuve_id OR NEW.candidat_id IS DISTINCT FROM OLD.candidat_id
       OR NEW.incident_id IS DISTINCT FROM OLD.incident_id OR NEW.constat IS DISTINCT FROM OLD.constat OR NEW.pieces_saisies IS DISTINCT FROM OLD.pieces_saisies
       OR NEW.declare_par IS DISTINCT FROM OLD.declare_par OR NEW.declare_le IS DISTINCT FROM OLD.declare_le
       OR NEW.note_suspendue IS DISTINCT FROM OLD.note_suspendue AND NOT (OLD.etat = 'rapporte' AND NEW.etat = 'clos') THEN
        RAISE EXCEPTION 'ent_exa_fraude : les faits constatés ne se modifient pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'clos' AND ((NEW.etat, NEW.decision, NEW.decision_motif, NEW.clos_par, NEW.clos_le, NEW.rapport_ref)
                              IS DISTINCT FROM (OLD.etat, OLD.decision, OLD.decision_motif, OLD.clos_par, OLD.clos_le, OLD.rapport_ref)
                              OR (OLD.transmission_declaree_le IS NOT NULL AND NEW.transmission_declaree_le IS DISTINCT FROM OLD.transmission_declaree_le)) THEN
        RAISE EXCEPTION 'ent_exa_fraude : une fraude close est définitive' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat <> OLD.etat AND NOT ((OLD.etat = 'constate' AND NEW.etat = 'rapporte') OR (OLD.etat = 'rapporte' AND NEW.etat = 'clos')) THEN
        RAISE EXCEPTION 'ent_exa_fraude : transition d''état impossible (constaté, rapporté, clos dans cet ordre)' USING ERRCODE = '23514';
    END IF;
    IF OLD.rapport_ref IS NOT NULL AND (NEW.rapport_ref IS DISTINCT FROM OLD.rapport_ref OR NEW.rapport_empreinte IS DISTINCT FROM OLD.rapport_empreinte) THEN
        RAISE EXCEPTION 'ent_exa_fraude : le rapport remis ne change pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_fraude_garde_trg ON public.ent_exa_fraude;
CREATE TRIGGER ent_exa_fraude_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_fraude
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_fraude_garde();

-- Témoins et signatures : ajoutés seulement, sur une fraude qui n'est pas close.
CREATE OR REPLACE FUNCTION public.ent_exa_fraude_annexe_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION '% : ajout seulement', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    SELECT etat INTO v_etat FROM public.ent_exa_fraude WHERE etablissement_id = NEW.etablissement_id AND id = NEW.fraude_id;
    IF v_etat IS NULL OR v_etat = 'clos' THEN
        RAISE EXCEPTION '% : la fraude est close', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_fraude_temoin_garde_trg ON public.ent_exa_fraude_temoin;
CREATE TRIGGER ent_exa_fraude_temoin_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_fraude_temoin
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_fraude_annexe_garde();
DROP TRIGGER IF EXISTS ent_exa_fraude_signature_garde_trg ON public.ent_exa_fraude_signature;
CREATE TRIGGER ent_exa_fraude_signature_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_fraude_signature
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_fraude_annexe_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_fraude', 'ent_exa_fraude_temoin', 'ent_exa_fraude_signature']);
