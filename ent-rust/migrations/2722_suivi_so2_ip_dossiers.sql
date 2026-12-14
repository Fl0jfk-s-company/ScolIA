-- 2722 — Socle 36, lot SO2 (1/2) « information préoccupante et signalement » : dossiers, rédacteurs, versions, validations
-- (36_SUIVI_SOCIAL.md §10.2, §10.3, §22 ; R-SOC12, R-SOC18, R-SOC19).
--
-- * `ent_ip_dossier` : un dossier de protection par élève et par démarche (IP à la CRIP, signalement au procureur), machine
--   d'états avant seulement (rédaction → validée → transmise → close) tenue par déclencheur.
-- * `ent_ip_redacteur` : le rédacteur et les co-rédacteurs désignés (R-SOC12 : ils voient leur IP et son statut, pas les suites).
-- * `ent_ip_version` : ajout seul ; le texte est scellé par la clé applicative (colonne `texte`, `enc:v1:`), l'empreinte SHA-256
--   du texte clair fige la version (R-SOC19). Corriger = ajouter une version.
-- * `ent_ip_validation` : ajout seul ; une validation par version, par une session ouverte avec une passkey (R-SOC38).
-- Aucun JSON, tableau ni BYTEA. Additive et rejouable ; fonctions avec `search_path`. Règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_ip_dossier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('ip', 'signalement')),
    etat TEXT NOT NULL DEFAULT 'redaction' CHECK (etat IN ('redaction', 'validee', 'transmise', 'close')),
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouvert_par_user_id UUID NOT NULL,
    clos_le TIMESTAMPTZ,
    motif_cloture_code TEXT CHECK (motif_cloture_code IS NULL OR motif_cloture_code IN
        ('suite_donnee', 'classement', 'sans_objet', 'erreur', 'majorite', 'autre')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ip_dossier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ip_dossier_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_dossier_cloture_chk CHECK ((etat = 'close') = (clos_le IS NOT NULL AND motif_cloture_code IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_ip_dossier_eleve_idx ON public.ent_ip_dossier (etablissement_id, eleve_id);
CREATE INDEX IF NOT EXISTS ent_ip_dossier_etat_idx ON public.ent_ip_dossier (etablissement_id, etat);

-- États : avant seulement ; rien d'autre ne change que l'état, la clôture et la date de modification.
CREATE OR REPLACE FUNCTION public.ent_trg_ip_dossier() RETURNS trigger AS $$
DECLARE
    v_ordre INTEGER[] := ARRAY[1, 2, 3, 4];
    v_old INTEGER;
    v_new INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ip_dossier : suppression interdite (clore le dossier)';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.ouvert_le IS DISTINCT FROM OLD.ouvert_le OR NEW.ouvert_par_user_id IS DISTINCT FROM OLD.ouvert_par_user_id THEN
        RAISE EXCEPTION 'ent_ip_dossier : seuls l''état et la clôture changent';
    END IF;
    v_old := array_position(ARRAY['redaction', 'validee', 'transmise', 'close'], OLD.etat);
    v_new := array_position(ARRAY['redaction', 'validee', 'transmise', 'close'], NEW.etat);
    IF v_new < v_old THEN
        RAISE EXCEPTION 'ent_ip_dossier : l''état ne recule pas (% vers %)', OLD.etat, NEW.etat;
    END IF;
    IF OLD.etat = 'close' THEN
        RAISE EXCEPTION 'ent_ip_dossier : dossier clos';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_ip_dossier_etats ON public.ent_ip_dossier;
CREATE TRIGGER ent_ip_dossier_etats BEFORE UPDATE OR DELETE ON public.ent_ip_dossier
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_dossier();

CREATE TABLE IF NOT EXISTS public.ent_ip_redacteur (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    user_id UUID NOT NULL,
    role_redaction TEXT NOT NULL CHECK (role_redaction IN ('auteur', 'co')),
    depuis TIMESTAMPTZ NOT NULL DEFAULT now(),
    designe_par_user_id UUID NOT NULL,
    PRIMARY KEY (dossier_id, user_id),
    CONSTRAINT ent_ip_redacteur_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ip_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    texte TEXT NOT NULL CHECK (char_length(texte) > 0),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    complement BOOLEAN NOT NULL DEFAULT false,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ip_version_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ip_version_numero_uq UNIQUE (dossier_id, numero),
    CONSTRAINT ent_ip_version_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_ip_dossier (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ip_validation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_id UUID NOT NULL,
    valide_par_user_id UUID NOT NULL,
    valide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Session ouverte avec une passkey (le serveur la vérifie ; seul l'identifiant de session est gardé).
    preuve_session_id UUID NOT NULL,
    CONSTRAINT ent_ip_validation_version_uq UNIQUE (version_id),
    CONSTRAINT ent_ip_validation_version_fk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES public.ent_ip_version (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_ip_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_ip_version', 'ent_ip_validation'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ip_ajout_seul()',
                       t || '_truncate', t);
    END LOOP;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_ip_dossier', 'ent_ip_redacteur', 'ent_ip_version', 'ent_ip_validation']);
