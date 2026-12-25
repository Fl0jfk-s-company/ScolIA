-- 2721 — Socle 36, lot SO1 « niveaux, cercles, journal » (36_SUIVI_SOCIAL.md §5, §6, §16, §17, §22 ; R-SOC1, R-SOC3, R-SOC17,
-- R-SOC25, R-SOC28, R-SOC38).
--
-- * `ent_sui_niveau` : niveaux d'activation N-1 (coordination) et N-2 (cabinet) par établissement ; N-0 est toujours actif.
--   N-1 exige l'attestation du DPO (objet du coffre) ; N-2 exige en plus la référence de l'hébergement HDS (base de contrat
--   du socle 34). Désactivation possible : la ligne reste, `actif` passe à faux (jamais de DELETE).
-- * `ent_sui_niveau_journal` : ajout seul, chaque activation et désactivation.
-- * `ent_sui_cercle_membre` : membres des cercles « protection », « psy », « social », « veille », « commission » ; une
--   appartenance se clôt (`au`), elle ne se supprime pas. La cellule protection compte au plus quatre membres actifs
--   (chef ou adjoint désigné + une à trois personnes) et **n'est jamais vidée** : le dernier membre actif ne se clôt pas
--   (R-SOC25), tenu par déclencheur.
-- * `ent_sui_parametre` : destinataires (CRIP, parquet) et délais de l'établissement.
-- * `ent_ip_empechement` : empêchement d'un membre de la cellule (CSOC-02 : le chef auteur présumé, ou absent).
-- * `ent_sui_adulte_confiance` : adultes de confiance désignés (demande « parler à un adulte »).
-- * `ent_sui_acces` : journal des accès en ajout seul, sans aucun contenu (R-SOC17).
-- Aucun JSON, aucun tableau, aucun BYTEA. Additive et rejouable ; les fonctions fixent leur `search_path`. Règle 38 : fin de tableau.


-- Niveaux d'activation.
CREATE TABLE IF NOT EXISTS public.ent_sui_niveau (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    niveau TEXT NOT NULL CHECK (niveau IN ('n1', 'n2')),
    actif BOOLEAN NOT NULL DEFAULT false,
    depuis TIMESTAMPTZ,
    attestation_dpo_objet_id UUID,
    hebergement_hds_ref TEXT CHECK (hebergement_hds_ref IS NULL OR char_length(btrim(hebergement_hds_ref)) BETWEEN 3 AND 120),
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, niveau),
    CONSTRAINT ent_sui_niveau_attestation_fk FOREIGN KEY (etablissement_id, attestation_dpo_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT,
    -- N-1 actif : avis écrit du DPO ; N-2 actif : avis du DPO et hébergement HDS déclaré.
    CONSTRAINT ent_sui_niveau_actif_chk CHECK (
        NOT actif OR (attestation_dpo_objet_id IS NOT NULL AND depuis IS NOT NULL
                      AND (niveau = 'n1' OR hebergement_hds_ref IS NOT NULL)))
);

CREATE TABLE IF NOT EXISTS public.ent_sui_niveau_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    niveau TEXT NOT NULL CHECK (niveau IN ('n1', 'n2')),
    action TEXT NOT NULL CHECK (action IN ('active', 'desactive')),
    par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 300)
);
CREATE INDEX IF NOT EXISTS ent_sui_niveau_journal_idx ON public.ent_sui_niveau_journal (etablissement_id, le);

-- Membres des cercles.
CREATE TABLE IF NOT EXISTS public.ent_sui_cercle_membre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cercle TEXT NOT NULL CHECK (cercle IN ('protection', 'psy', 'social', 'veille', 'commission')),
    agent_id UUID NOT NULL,
    role_cercle TEXT NOT NULL CHECK (role_cercle IN ('titulaire', 'remplacant', 'delegue', 'membre')),
    du DATE NOT NULL,
    au DATE,
    ajoute_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_cercle_membre_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sui_cercle_membre_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_cercle_membre_periode_chk CHECK (au IS NULL OR au >= du)
);
-- Une personne n'a qu'une appartenance active par cercle.
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_cercle_membre_actif_uq
    ON public.ent_sui_cercle_membre (etablissement_id, cercle, agent_id) WHERE au IS NULL;
CREATE INDEX IF NOT EXISTS ent_sui_cercle_membre_agent_idx ON public.ent_sui_cercle_membre (etablissement_id, agent_id);

-- R-SOC25 : la cellule protection n'est jamais vide et ne dépasse pas quatre membres actifs.
CREATE OR REPLACE FUNCTION public.ent_trg_sui_cellule_protection() RETURNS trigger AS $$
DECLARE
    v_actifs INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_sui_cercle_membre : suppression interdite (clore l''appartenance)';
    END IF;
    IF TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
           OR NEW.cercle IS DISTINCT FROM OLD.cercle OR NEW.agent_id IS DISTINCT FROM OLD.agent_id
           OR NEW.du IS DISTINCT FROM OLD.du OR NEW.role_cercle IS DISTINCT FROM OLD.role_cercle THEN
            RAISE EXCEPTION 'ent_sui_cercle_membre : seule la clôture (au) est modifiable';
        END IF;
        IF OLD.au IS NOT NULL AND NEW.au IS DISTINCT FROM OLD.au THEN
            RAISE EXCEPTION 'ent_sui_cercle_membre : appartenance déjà close';
        END IF;
    END IF;
    IF NEW.cercle = 'protection' THEN
        PERFORM pg_advisory_xact_lock(hashtextextended('sui_cellule_protection:' || NEW.etablissement_id::text, 0));
        IF TG_OP = 'INSERT' AND NEW.au IS NULL THEN
            SELECT count(*) INTO v_actifs FROM public.ent_sui_cercle_membre
             WHERE etablissement_id = NEW.etablissement_id AND cercle = 'protection' AND au IS NULL;
            IF v_actifs >= 4 THEN
                RAISE EXCEPTION 'cellule protection : au plus quatre membres actifs';
            END IF;
        ELSIF TG_OP = 'UPDATE' AND OLD.au IS NULL AND NEW.au IS NOT NULL THEN
            SELECT count(*) INTO v_actifs FROM public.ent_sui_cercle_membre
             WHERE etablissement_id = NEW.etablissement_id AND cercle = 'protection' AND au IS NULL AND id <> NEW.id;
            IF v_actifs = 0 THEN
                RAISE EXCEPTION 'cellule protection : le dernier membre actif ne peut pas être retiré (R-SOC25)';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_sui_cellule_protection ON public.ent_sui_cercle_membre;
CREATE TRIGGER ent_sui_cellule_protection BEFORE INSERT OR UPDATE OR DELETE ON public.ent_sui_cercle_membre
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_cellule_protection();

-- Paramètres de l'établissement (destinataires des informations préoccupantes, délais).
CREATE TABLE IF NOT EXISTS public.ent_sui_parametre (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    crip_libelle TEXT CHECK (crip_libelle IS NULL OR char_length(btrim(crip_libelle)) BETWEEN 1 AND 160),
    crip_canal TEXT CHECK (crip_canal IS NULL OR crip_canal IN ('courriel_securise', 'formulaire', 'courrier')),
    crip_adresse TEXT CHECK (crip_adresse IS NULL OR char_length(btrim(crip_adresse)) BETWEEN 3 AND 300),
    parquet_libelle TEXT CHECK (parquet_libelle IS NULL OR char_length(btrim(parquet_libelle)) BETWEEN 1 AND 160),
    parquet_adresse TEXT CHECK (parquet_adresse IS NULL OR char_length(btrim(parquet_adresse)) BETWEEN 3 AND 300),
    delai_prise_heures SMALLINT NOT NULL DEFAULT 24 CHECK (delai_prise_heures BETWEEN 1 AND 168),
    delai_reponse_demande_heures SMALLINT NOT NULL DEFAULT 48 CHECK (delai_reponse_demande_heures BETWEEN 1 AND 336),
    relance_ip_jours SMALLINT NOT NULL DEFAULT 15 CHECK (relance_ip_jours BETWEEN 1 AND 90),
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Un canal sans adresse ne sert à rien : les deux vont ensemble.
    CONSTRAINT ent_sui_parametre_crip_chk CHECK ((crip_canal IS NULL) = (crip_adresse IS NULL))
);

-- Empêchement d'un membre de la cellule protection (CSOC-02).
CREATE TABLE IF NOT EXISTS public.ent_ip_empechement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    motif_code TEXT NOT NULL CHECK (motif_code IN ('auteur_presume', 'absence', 'autre')),
    du DATE NOT NULL,
    au DATE,
    declare_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ip_empechement_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ip_empechement_periode_chk CHECK (au IS NULL OR au >= du)
);
CREATE INDEX IF NOT EXISTS ent_ip_empechement_idx ON public.ent_ip_empechement (etablissement_id, agent_id, du);

-- Adultes de confiance.
CREATE TABLE IF NOT EXISTS public.ent_sui_adulte_confiance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    designe_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sui_adulte_confiance_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_sui_adulte_confiance_periode_chk CHECK (au IS NULL OR au >= du)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sui_adulte_confiance_actif_uq
    ON public.ent_sui_adulte_confiance (etablissement_id, agent_id) WHERE au IS NULL;

-- Journal des accès : ajout seul, sans contenu (R-SOC17).
CREATE TABLE IF NOT EXISTS public.ent_sui_acces (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acteur_user_id UUID NOT NULL,
    casquette TEXT NOT NULL CHECK (char_length(casquette) BETWEEN 1 AND 40),
    cercle TEXT NOT NULL CHECK (cercle IN ('protection', 'psy', 'social', 'veille', 'commission', 'direction')),
    categorie TEXT NOT NULL CHECK (char_length(categorie) BETWEEN 1 AND 60),
    objet_id UUID,
    contexte TEXT CHECK (contexte IS NULL OR char_length(contexte) <= 120),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_sui_acces_idx ON public.ent_sui_acces (etablissement_id, cercle, le);

CREATE OR REPLACE FUNCTION public.ent_trg_sui_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_sui_niveau_journal', 'ent_sui_acces'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_sui_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_sui_ajout_seul()',
                       t || '_truncate', t);
    END LOOP;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_sui_niveau', 'ent_sui_niveau_journal', 'ent_sui_cercle_membre', 'ent_sui_parametre',
                           'ent_ip_empechement', 'ent_sui_adulte_confiance', 'ent_sui_acces']);
