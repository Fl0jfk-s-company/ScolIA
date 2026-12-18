-- 2461 — Socle 23, lot B1 : conseils de classe, modèle et planification (`23_BULLETINS.md` §7.1, §7.2, §21, §23.2).
-- Contenu : types de mentions (R-B4 : jamais « avertissement » ni « blâme »), séries de conseils, conseils (un par classe et
-- période), journal des transitions (ajout seul, écrit par un déclencheur : aucune transition n'échappe à la trace),
-- délégations de présidence (ajout seul), participants.
-- La machine d'états est EN BASE (R-B2) : états `planifie → prepare → en_seance → tenu → clos`, `reouvert` depuis `tenu`,
-- `annule` depuis `planifie` ou `prepare` ; un conseil `tenu` ou `clos` est verrouillé (rien d'autre que son état ne change).
-- Écarts assumés avec le §21 : pas de `delegation_id` sur le conseil (référence circulaire ; la présidence effective se lit
-- dans `cns_delegation`) ; personnes = comptes `ent_user` (les délégués sans compte viendront avec le socle 46) ;
-- `instantane_id` / `instantane_version` sont posés par le lot B2 (aucune clé étrangère tant que l'instantané n'est pas modélisé).
-- Aucun JSON, aucun BYTEA. Additive et rejouable. Les relations sont qualifiées `public.`.

-- ───────────────────────── 1. Types de mentions ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_mention_type (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL,
    libelle TEXT NOT NULL,
    nature TEXT NOT NULL,
    imprimee BOOLEAN NOT NULL DEFAULT true,
    ordre SMALLINT NOT NULL DEFAULT 0,
    regle_moyenne_min NUMERIC(5,2),
    regle_aucune_sous NUMERIC(5,2),
    regle_absences_nj_max SMALLINT,
    archive_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_mention_type_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_mention_type_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT cns_mention_type_code_chk CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    CONSTRAINT cns_mention_type_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 80),
    -- R-B4 / R-B10 : l'avertissement et le blâme sont des sanctions (R. 511-13), jamais des mentions.
    CONSTRAINT cns_mention_type_sanction_chk CHECK (libelle !~* 'avertissement|bl[aâ]me' AND code !~* 'avertissement|blame'),
    CONSTRAINT cns_mention_type_nature_chk CHECK (nature IN ('distinction', 'mise_en_garde')),
    CONSTRAINT cns_mention_type_regles_chk CHECK (
        (regle_moyenne_min IS NULL OR regle_moyenne_min BETWEEN 0 AND 20)
        AND (regle_aucune_sous IS NULL OR regle_aucune_sous BETWEEN 0 AND 20)
        AND (regle_absences_nj_max IS NULL OR regle_absences_nj_max >= 0))
);

-- ───────────────────────── 2. Séries ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_serie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    periode_ref_id UUID NOT NULL,
    niveau_id UUID REFERENCES public.ent_niveau (id),
    libelle TEXT NOT NULL,
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_serie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_serie_periode_fk FOREIGN KEY (periode_ref_id, etablissement_id)
        REFERENCES public.ent_periode (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT cns_serie_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120)
);
-- Une série par (période, niveau) ; « tous niveaux » compte comme un niveau.
CREATE UNIQUE INDEX IF NOT EXISTS cns_serie_periode_niveau_uq
    ON public.cns_serie (etablissement_id, periode_ref_id, COALESCE(niveau_id, '00000000-0000-0000-0000-000000000000'::uuid));

-- ───────────────────────── 3. Conseils ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_conseil (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    serie_id UUID,
    classe_id UUID NOT NULL,
    periode_id UUID NOT NULL,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ,
    salle_id UUID REFERENCES public.ent_salle (id),
    president_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    secretaire_user_id UUID REFERENCES public.ent_user (id),
    etat TEXT NOT NULL DEFAULT 'planifie',
    instantane_id UUID,
    instantane_version INTEGER,
    mode_doublon BOOLEAN NOT NULL DEFAULT false,
    tenu_le TIMESTAMPTZ,
    rouvert_jusqu_au TIMESTAMPTZ,
    motif_etat_code TEXT,
    motif_etat_texte TEXT,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_conseil_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_conseil_serie_fk FOREIGN KEY (etablissement_id, serie_id)
        REFERENCES public.cns_serie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_conseil_classe_fk FOREIGN KEY (classe_id, etablissement_id)
        REFERENCES public.ent_classe (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT cns_conseil_periode_fk FOREIGN KEY (periode_id, etablissement_id)
        REFERENCES public.ent_periode (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT cns_conseil_etat_chk CHECK (etat IN ('planifie', 'prepare', 'en_seance', 'tenu', 'reouvert', 'clos', 'annule')),
    CONSTRAINT cns_conseil_fin_chk CHECK (fin IS NULL OR fin > debut),
    CONSTRAINT cns_conseil_motif_chk CHECK (motif_etat_texte IS NULL OR char_length(btrim(motif_etat_texte)) BETWEEN 1 AND 500),
    -- Une annulation et une réouverture se motivent ; une réouverture a une durée (R-B2).
    CONSTRAINT cns_conseil_annule_motif_chk CHECK (etat <> 'annule' OR motif_etat_texte IS NOT NULL),
    CONSTRAINT cns_conseil_reouvert_chk CHECK (etat <> 'reouvert' OR (motif_etat_texte IS NOT NULL AND rouvert_jusqu_au IS NOT NULL)),
    CONSTRAINT cns_conseil_tenu_chk CHECK (etat NOT IN ('tenu', 'clos') OR tenu_le IS NOT NULL),
    CONSTRAINT cns_conseil_instantane_chk CHECK ((instantane_id IS NULL) = (instantane_version IS NULL))
);
-- Un seul conseil vivant par (classe, période) : un conseil annulé n'empêche pas d'en replanifier un autre.
CREATE UNIQUE INDEX IF NOT EXISTS cns_conseil_classe_periode_uq
    ON public.cns_conseil (etablissement_id, classe_id, periode_id) WHERE etat <> 'annule';
CREATE INDEX IF NOT EXISTS cns_conseil_debut_idx ON public.cns_conseil (etablissement_id, debut);
CREATE INDEX IF NOT EXISTS cns_conseil_serie_idx ON public.cns_conseil (etablissement_id, serie_id) WHERE serie_id IS NOT NULL;

-- ───────────────────────── 4. Journal des transitions (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_conseil_transition (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    de TEXT,
    vers TEXT NOT NULL,
    par_user_id UUID,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    motif TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_conseil_transition_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_conseil_transition_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cns_conseil_transition_idx ON public.cns_conseil_transition (etablissement_id, conseil_id, le);

CREATE OR REPLACE FUNCTION public.cns_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : table en ajout seul (R-B3)', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS cns_conseil_transition_garde ON public.cns_conseil_transition;
CREATE TRIGGER cns_conseil_transition_garde BEFORE UPDATE OR DELETE ON public.cns_conseil_transition
    FOR EACH ROW EXECUTE FUNCTION public.cns_ajout_seul();

-- ───────────────────────── 5. Délégations de présidence (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_delegation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    delegant_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    delegue_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    serie_id UUID,
    conseil_id UUID,
    du TIMESTAMPTZ NOT NULL,
    au TIMESTAMPTZ NOT NULL,
    motif TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_delegation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_delegation_serie_fk FOREIGN KEY (etablissement_id, serie_id)
        REFERENCES public.cns_serie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_delegation_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    -- Une délégation vise une série OU un conseil, jamais les deux ni aucun.
    CONSTRAINT cns_delegation_cible_chk CHECK ((serie_id IS NOT NULL) <> (conseil_id IS NOT NULL)),
    CONSTRAINT cns_delegation_personnes_chk CHECK (delegant_user_id <> delegue_user_id),
    CONSTRAINT cns_delegation_duree_chk CHECK (au > du),
    CONSTRAINT cns_delegation_motif_chk CHECK (char_length(btrim(motif)) BETWEEN 1 AND 300)
);
CREATE INDEX IF NOT EXISTS cns_delegation_conseil_idx ON public.cns_delegation (etablissement_id, conseil_id) WHERE conseil_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS cns_delegation_serie_idx ON public.cns_delegation (etablissement_id, serie_id) WHERE serie_id IS NOT NULL;
DROP TRIGGER IF EXISTS cns_delegation_garde ON public.cns_delegation;
CREATE TRIGGER cns_delegation_garde BEFORE UPDATE OR DELETE ON public.cns_delegation
    FOR EACH ROW EXECUTE FUNCTION public.cns_ajout_seul();

-- ───────────────────────── 6. Participants ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_participant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    role TEXT NOT NULL,
    eleve_cas_id UUID,
    presence TEXT NOT NULL DEFAULT 'convoque',
    emarge_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_participant_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_participant_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_participant_eleve_fk FOREIGN KEY (etablissement_id, eleve_cas_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_participant_role_chk CHECK (role IN (
        'president', 'pp', 'professeur', 'cpe', 'psyen', 'delegue_parents', 'delegue_eleves', 'invite_cas', 'secretaire')),
    CONSTRAINT cns_participant_presence_chk CHECK (presence IN ('convoque', 'present', 'excuse', 'absent', 'distance')),
    -- Un invité pour un cas n'accède qu'au point de cet élève (R-B6) : il a toujours un élève, les autres jamais.
    CONSTRAINT cns_participant_cas_chk CHECK ((role = 'invite_cas') = (eleve_cas_id IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS cns_participant_uq
    ON public.cns_participant (etablissement_id, conseil_id, user_id, role, COALESCE(eleve_cas_id, '00000000-0000-0000-0000-000000000000'::uuid));

-- ───────────────────────── 7. Machine d'états et verrou (R-B2) ─────────────────────────
CREATE OR REPLACE FUNCTION public.cns_conseil_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    ok BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cns_conseil : un conseil ne se supprime pas, il s''annule' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.etat <> 'planifie' THEN
            RAISE EXCEPTION 'cns_conseil : un conseil naît « planifie »' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.classe_id IS DISTINCT FROM OLD.classe_id OR NEW.periode_id IS DISTINCT FROM OLD.periode_id
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cns_conseil : la classe et la période d''un conseil ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.version < OLD.version THEN
        RAISE EXCEPTION 'cns_conseil : la version ne recule pas' USING ERRCODE = '23514';
    END IF;
    -- Verrou (R-B2) : passé « prepare », la date, la présidence, la salle, le secrétaire et la série ne changent plus,
    -- même au cours d'un changement d'état. Seule une réouverture motivée rouvre l'examen, jamais le planning.
    IF OLD.etat NOT IN ('planifie', 'prepare') AND (
        NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin
        OR NEW.salle_id IS DISTINCT FROM OLD.salle_id OR NEW.president_user_id IS DISTINCT FROM OLD.president_user_id
        OR NEW.secretaire_user_id IS DISTINCT FROM OLD.secretaire_user_id OR NEW.serie_id IS DISTINCT FROM OLD.serie_id) THEN
        RAISE EXCEPTION 'cns_conseil : un conseil % est verrouillé (réouverture motivée pour un conseil tenu)', OLD.etat
            USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat THEN
        ok := (OLD.etat, NEW.etat) IN (
            ('planifie', 'prepare'), ('planifie', 'annule'),
            ('prepare', 'en_seance'), ('prepare', 'planifie'), ('prepare', 'annule'),
            ('en_seance', 'tenu'),
            ('tenu', 'reouvert'), ('tenu', 'clos'),
            ('reouvert', 'tenu'));
        IF NOT ok THEN
            RAISE EXCEPTION 'cns_conseil : transition % → % interdite', OLD.etat, NEW.etat USING ERRCODE = '23514';
        END IF;
        INSERT INTO public.cns_conseil_transition (etablissement_id, conseil_id, de, vers, par_user_id, motif)
        VALUES (NEW.etablissement_id, NEW.id, OLD.etat, NEW.etat, NEW.modifie_par, NEW.motif_etat_texte);
    ELSIF OLD.etat IN ('tenu', 'clos', 'annule') THEN
        RAISE EXCEPTION 'cns_conseil : un conseil % est verrouillé (réouverture motivée pour un conseil tenu)', OLD.etat
            USING ERRCODE = '23514';
    ELSIF NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin
          OR NEW.salle_id IS DISTINCT FROM OLD.salle_id THEN
        -- Un report (même état, autre créneau) laisse sa trace et son motif.
        INSERT INTO public.cns_conseil_transition (etablissement_id, conseil_id, de, vers, par_user_id, motif)
        VALUES (NEW.etablissement_id, NEW.id, OLD.etat, NEW.etat, NEW.modifie_par, NEW.motif_etat_texte);
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cns_conseil_garde ON public.cns_conseil;
CREATE TRIGGER cns_conseil_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cns_conseil
    FOR EACH ROW EXECUTE FUNCTION public.cns_conseil_garde();

-- La naissance d'un conseil se journalise APRÈS l'insertion (la clé étrangère du journal vise la ligne créée).
CREATE OR REPLACE FUNCTION public.cns_conseil_naissance() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    INSERT INTO public.cns_conseil_transition (etablissement_id, conseil_id, de, vers, par_user_id, motif)
    VALUES (NEW.etablissement_id, NEW.id, NULL, NEW.etat, NEW.modifie_par, NULL);
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS cns_conseil_naissance ON public.cns_conseil;
CREATE TRIGGER cns_conseil_naissance AFTER INSERT ON public.cns_conseil
    FOR EACH ROW EXECUTE FUNCTION public.cns_conseil_naissance();

SELECT ent_rls_poser(ARRAY['cns_mention_type', 'cns_serie', 'cns_conseil', 'cns_conseil_transition', 'cns_delegation', 'cns_participant']);
