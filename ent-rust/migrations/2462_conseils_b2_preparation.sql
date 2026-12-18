-- 2462 — Socle 23, lot B2 : préparation du conseil de classe (`23_BULLETINS.md` §7.3, §21, §23.2).
-- Contenu : avis des professeurs et notes au président (BUL-124, BUL-125), marquage des élèves « à discuter » (BUL-122).
-- Les deux tables ne s'écrivent que tant que le conseil est « planifie » ou « prepare » (déclencheur : « jusqu'à l'ouverture de
-- la séance », BUL-125) ; la suppression reste possible une fois le conseil clos ou annulé seulement (purge de fin d'année + 1 an,
-- §15, jamais pendant ni après la tenue). Une note au président n'est jamais projetée (R-B5) : le service la filtre, la table
-- n'a pas de vue séance. Aucun JSON, aucun BYTEA. Additive et rejouable. Les relations sont qualifiées `public.`.

-- ───────────────────────── 1. Avis et notes au président ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_avis_professeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    auteur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    nature TEXT NOT NULL,
    texte TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_avis_professeur_etab_id_uq UNIQUE (etablissement_id, id),
    -- Un avis (ou une note) par auteur, élève et conseil : le déposer de nouveau le remplace.
    CONSTRAINT cns_avis_professeur_auteur_uq UNIQUE (etablissement_id, conseil_id, eleve_id, auteur_user_id, nature),
    CONSTRAINT cns_avis_professeur_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_avis_professeur_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_avis_professeur_nature_chk CHECK (nature IN ('avis', 'note_president')),
    CONSTRAINT cns_avis_professeur_texte_chk CHECK (char_length(btrim(texte)) BETWEEN 1 AND 600)
);
CREATE INDEX IF NOT EXISTS cns_avis_professeur_conseil_idx ON public.cns_avis_professeur (etablissement_id, conseil_id, eleve_id);

-- ───────────────────────── 2. Élèves à discuter ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_marquage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    auteur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    motif_code TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_marquage_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_marquage_uq UNIQUE (etablissement_id, conseil_id, eleve_id, auteur_user_id, motif_code),
    CONSTRAINT cns_marquage_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_marquage_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_marquage_motif_chk CHECK (motif_code IN (
        'difficultes', 'progres', 'comportement', 'assiduite', 'orientation', 'famille', 'autre'))
);
CREATE INDEX IF NOT EXISTS cns_marquage_conseil_idx ON public.cns_marquage (etablissement_id, conseil_id, eleve_id);

-- ───────────────────────── 3. Garde : écriture jusqu'à l'ouverture de la séance ─────────────────────────
CREATE OR REPLACE FUNCTION public.cns_preparation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_conseil UUID;
BEGIN
    v_conseil := CASE WHEN TG_OP = 'DELETE' THEN OLD.conseil_id ELSE NEW.conseil_id END;
    SELECT etat INTO v_etat FROM public.cns_conseil
     WHERE etablissement_id = CASE WHEN TG_OP = 'DELETE' THEN OLD.etablissement_id ELSE NEW.etablissement_id END
       AND id = v_conseil FOR SHARE;
    IF TG_OP = 'DELETE' THEN
        IF v_etat NOT IN ('planifie', 'prepare', 'clos', 'annule') THEN
            RAISE EXCEPTION '% : pas de suppression pendant ni juste après la séance (conseil %)', TG_TABLE_NAME, v_etat
                USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF v_etat NOT IN ('planifie', 'prepare') THEN
        RAISE EXCEPTION '% : la préparation est fermée (conseil %)', TG_TABLE_NAME, v_etat USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
        OR NEW.conseil_id IS DISTINCT FROM OLD.conseil_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
        OR NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le
        OR to_jsonb(NEW) -> 'nature' IS DISTINCT FROM to_jsonb(OLD) -> 'nature'
        OR to_jsonb(NEW) -> 'motif_code' IS DISTINCT FROM to_jsonb(OLD) -> 'motif_code') THEN
        RAISE EXCEPTION '% : le conseil, l''élève, l''auteur, la nature et le motif ne changent pas', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS cns_avis_professeur_garde ON public.cns_avis_professeur;
CREATE TRIGGER cns_avis_professeur_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cns_avis_professeur
    FOR EACH ROW EXECUTE FUNCTION public.cns_preparation_garde();
DROP TRIGGER IF EXISTS cns_marquage_garde ON public.cns_marquage;
CREATE TRIGGER cns_marquage_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cns_marquage
    FOR EACH ROW EXECUTE FUNCTION public.cns_preparation_garde();

-- ───────────────────────── 4. RLS ─────────────────────────
SELECT ent_rls_poser(ARRAY['cns_avis_professeur', 'cns_marquage']);
