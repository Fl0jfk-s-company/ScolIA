-- 2975 — Socle 48 (comptabilité), lot CG8b : les exports FEC sont conservés (`48_COMPTABILITE.md` §35.5, R-CG37). Un export
-- enregistré reçoit un numéro continu par exercice, garde son contenu à l'octet près et son empreinte SHA-256 : le
-- re-téléchargement redonne exactement le même fichier, et toute altération en base se détecte à la relecture. Un export ne se
-- modifie ni ne se supprime ; il s'annule (motif, auteur, date) et le suivant prend le numéro suivant. Aucune colonne JSON ni
-- tableau (D-036). Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_fec (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    nom_fichier TEXT NOT NULL CHECK (nom_fichier ~ '^[0-9]{9}FEC[0-9]{8}\.txt$'),
    provisoire BOOLEAN NOT NULL,
    nb_ecritures BIGINT NOT NULL CHECK (nb_ecritures >= 0),
    nb_lignes BIGINT NOT NULL CHECK (nb_lignes >= 0),
    nb_anomalies INTEGER NOT NULL CHECK (nb_anomalies >= 0),
    contenu TEXT NOT NULL CHECK (length(contenu) > 0),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    produit_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    produit_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_par_user_id UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(btrim(annule_motif)) BETWEEN 3 AND 300),
    CONSTRAINT ent_cg_fec_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_fec_numero_uq UNIQUE (etablissement_id, exercice_id, numero),
    CONSTRAINT ent_cg_fec_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fec_annule_chk CHECK ((annule_le IS NULL) = (annule_par_user_id IS NULL) AND (annule_le IS NULL) = (annule_motif IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_fec_exercice_idx ON public.ent_cg_fec (etablissement_id, exercice_id, numero DESC);

-- Garde : jamais de suppression ; seule l'annulation (une fois, avec auteur, date et motif) modifie une ligne.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_fec_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'FEC : un export enregistré ne se supprime pas (l''annuler)';
    END IF;
    IF OLD.annule_le IS NOT NULL THEN
        RAISE EXCEPTION 'FEC : export déjà annulé';
    END IF;
    IF NEW.annule_le IS NULL OR NEW.annule_par_user_id IS NULL OR NEW.annule_motif IS NULL THEN
        RAISE EXCEPTION 'FEC : seul l''annulation (auteur, date, motif) modifie un export';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.entite_id IS DISTINCT FROM OLD.entite_id OR NEW.exercice_id IS DISTINCT FROM OLD.exercice_id
       OR NEW.numero IS DISTINCT FROM OLD.numero OR NEW.nom_fichier IS DISTINCT FROM OLD.nom_fichier
       OR NEW.provisoire IS DISTINCT FROM OLD.provisoire OR NEW.nb_ecritures IS DISTINCT FROM OLD.nb_ecritures
       OR NEW.nb_lignes IS DISTINCT FROM OLD.nb_lignes OR NEW.nb_anomalies IS DISTINCT FROM OLD.nb_anomalies
       OR NEW.contenu IS DISTINCT FROM OLD.contenu OR NEW.empreinte IS DISTINCT FROM OLD.empreinte
       OR NEW.produit_par_user_id IS DISTINCT FROM OLD.produit_par_user_id OR NEW.produit_le IS DISTINCT FROM OLD.produit_le THEN
        RAISE EXCEPTION 'FEC : contenu d''un export immuable';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_fec_garde ON public.ent_cg_fec;
CREATE TRIGGER ent_cg_fec_garde BEFORE UPDATE OR DELETE ON public.ent_cg_fec
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_fec_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_fec']);

-- Gestes des exports FEC : liste fermée du journal, relue dans la contrainte courante (les lots voisins y ajoutent les leurs).
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['fec_enregistre', 'fec_retelecharge', 'fec_annule'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
