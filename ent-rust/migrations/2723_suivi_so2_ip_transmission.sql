-- 2723 — Socle 36, lot SO2 (2/2) : information des titulaires, transmission, retours, pièces
-- (36_SUIVI_SOCIAL.md §10.2, §10.3, §22 ; R-SOC6, R-SOC9, R-SOC18, R-SOC19).
--
-- * `ent_ip_information_titulaires` : la décision humaine d'informer ou non les titulaires (L226-2-1), motif codé si non
--   informés ; ajout seul, une décision par dossier. ScolIA n'envoie rien (R-SOC6).
-- * `ent_ip_transmission` : ajout seul ; ne vise qu'une version **validée** ; rappelle l'empreinte transmise (R-SOC19) ; pour
--   une IP, la décision sur l'information des titulaires doit exister. L'accusé de réception s'ajoute en ligne séparée.
-- * `ent_ip_retour` : retours de la CRIP ou du parquet ; ajout seul.
-- * `ent_ip_piece` : pièces du coffre rattachées au dossier ; ajout seul.
-- Aucun JSON, tableau ni BYTEA. Additive et rejouable. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_ip_information_titulaires (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('informes', 'non_informes')),
    motif_code TEXT CHECK (motif_code IS NULL OR motif_code IN
        ('danger_pour_l_enfant', 'risque_de_pression', 'auteur_presume_titulaire', 'autre_interet_contraire')),
    par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    moyen TEXT CHECK (moyen IS NULL OR moyen IN ('entretien', 'telephone', 'courrier', 'autre')),
    CONSTRAINT ent_ip_information_dossier_uq UNIQUE (dossier_id),
    CONSTRAINT ent_ip_information_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_information_coherence_chk CHECK (
        (decision = 'informes' AND motif_code IS NULL) OR (decision = 'non_informes' AND motif_code IS NOT NULL AND moyen IS NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_ip_transmission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    version_id UUID NOT NULL,
    destinataire TEXT NOT NULL CHECK (destinataire IN ('crip', 'parquet')),
    canal TEXT NOT NULL CHECK (canal IN ('courriel_securise', 'formulaire', 'courrier', 'main_propre', 'telephone')),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    transmis_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    transmis_par_user_id UUID NOT NULL,
    accuse_objet_id UUID,
    CONSTRAINT ent_ip_transmission_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ip_transmission_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_transmission_version_fk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES public.ent_ip_version (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_transmission_accuse_fk FOREIGN KEY (etablissement_id, accuse_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ip_transmission_dossier_idx ON public.ent_ip_transmission (etablissement_id, dossier_id, transmis_le);

-- Une transmission vise la version validée, avec la même empreinte ; une IP ne part pas sans décision sur l'information.
CREATE OR REPLACE FUNCTION public.ent_trg_ip_transmission() RETURNS trigger AS $$
DECLARE
    v_emp TEXT;
    v_dossier UUID;
    v_nature TEXT;
BEGIN
    SELECT v.empreinte, v.dossier_id INTO v_emp, v_dossier FROM public.ent_ip_version v
     WHERE v.etablissement_id = NEW.etablissement_id AND v.id = NEW.version_id;
    IF v_dossier IS DISTINCT FROM NEW.dossier_id THEN
        RAISE EXCEPTION 'ent_ip_transmission : version d''un autre dossier';
    END IF;
    IF v_emp IS DISTINCT FROM NEW.empreinte THEN
        RAISE EXCEPTION 'ent_ip_transmission : empreinte différente de la version (R-SOC19)';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM public.ent_ip_validation w WHERE w.etablissement_id = NEW.etablissement_id AND w.version_id = NEW.version_id) THEN
        RAISE EXCEPTION 'ent_ip_transmission : version non validée';
    END IF;
    SELECT d.nature INTO v_nature FROM public.ent_ip_dossier d WHERE d.etablissement_id = NEW.etablissement_id AND d.id = NEW.dossier_id;
    IF v_nature = 'ip' AND NEW.destinataire <> 'crip' THEN
        RAISE EXCEPTION 'ent_ip_transmission : une information préoccupante va à la CRIP';
    END IF;
    IF v_nature = 'ip' AND NOT EXISTS (SELECT 1 FROM public.ent_ip_information_titulaires i
                                        WHERE i.etablissement_id = NEW.etablissement_id AND i.dossier_id = NEW.dossier_id) THEN
        RAISE EXCEPTION 'ent_ip_transmission : décision sur l''information des titulaires manquante (R-SOC9)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_ip_transmission_regles ON public.ent_ip_transmission;
CREATE TRIGGER ent_ip_transmission_regles BEFORE INSERT ON public.ent_ip_transmission
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_transmission();

CREATE TABLE IF NOT EXISTS public.ent_ip_retour (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    nature_code TEXT NOT NULL CHECK (nature_code IN ('accuse', 'evaluation_en_cours', 'mesure', 'classement', 'demande_complement', 'autre')),
    recu_le DATE NOT NULL,
    objet_id UUID,
    saisi_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ip_retour_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_retour_objet_fk FOREIGN KEY (etablissement_id, objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ip_retour_dossier_idx ON public.ent_ip_retour (etablissement_id, dossier_id, recu_le);

CREATE TABLE IF NOT EXISTS public.ent_ip_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    objet_id UUID NOT NULL,
    ajoutee_par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ip_piece_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_piece_objet_fk FOREIGN KEY (etablissement_id, objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_piece_uq UNIQUE (dossier_id, objet_id)
);

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_ip_information_titulaires', 'ent_ip_transmission', 'ent_ip_retour', 'ent_ip_piece'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        -- La transmission accepte l'ajout de l'accusé (une seule fois) ; les autres tables sont en ajout seul strict.
        IF t = 'ent_ip_transmission' THEN
            CONTINUE;
        END IF;
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_truncate', t);
    END LOOP;
END
$$;

-- Transmission : seul l'accusé de réception se pose, une fois ; jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_trg_ip_transmission_accuse() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ip_transmission est en ajout seul (DELETE interdit)';
    END IF;
    IF OLD.accuse_objet_id IS NOT NULL
       OR (to_jsonb(NEW) - 'accuse_objet_id') IS DISTINCT FROM (to_jsonb(OLD) - 'accuse_objet_id') THEN
        RAISE EXCEPTION 'ent_ip_transmission : seul l''accusé de réception se pose, une fois';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_ip_transmission_accuse ON public.ent_ip_transmission;
CREATE TRIGGER ent_ip_transmission_accuse BEFORE UPDATE OR DELETE ON public.ent_ip_transmission
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_transmission_accuse();
DROP TRIGGER IF EXISTS ent_ip_transmission_truncate ON public.ent_ip_transmission;
CREATE TRIGGER ent_ip_transmission_truncate BEFORE TRUNCATE ON public.ent_ip_transmission
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_ip_information_titulaires', 'ent_ip_transmission', 'ent_ip_retour', 'ent_ip_piece']);
