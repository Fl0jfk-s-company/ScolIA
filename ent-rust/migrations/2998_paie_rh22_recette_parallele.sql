-- 2998 — Socle 49 (paie), lots RH5 et RH22 : recette parallèle (comparaison avec le résultat officiel) et reprise des cumuls
-- (`docs/socles/49_PAIE.md` §34.9, K-RH1 à K-RH3 ; RHP-189 ; R-RH65).
--
-- * `ent_paie_comparaison` : une comparaison d'un calcul de ScolIA avec le résultat officiel importé (un seul adaptateur, Q-RH2).
--   Au plus une comparaison OUVERTE par calcul ; elle se clôt seulement sans écart ouvert (aucun critère manqué ne se contourne).
-- * `ent_paie_officiel_bulletin` et `_ligne` : ce qui a été importé, en ajout seul. Un bulletin dont le matricule n'est pas
--   rapproché reste en quarantaine (RHP-189), jamais ignoré.
-- * `ent_paie_ecart` : chaque écart (net à payer K-RH1, lignes K-RH2, brut, net social, net imposable et PAS K-RH3, bulletin
--   manquant ou en quarantaine). Seule l'explication d'un écart se modifie, une fois, avec son auteur.
-- Montants en centimes, taux en millionièmes : entiers seulement. Aucun JSON. Additive et rejouable.

SELECT public.ent_rh_journal_autoriser('officiel_importe,ecart_explique,comparaison_close,cumuls_repris');

CREATE TABLE IF NOT EXISTS public.ent_paie_comparaison (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    calcul_id UUID NOT NULL,
    source_libelle TEXT NOT NULL CHECK (char_length(btrim(source_libelle)) BETWEEN 3 AND 80),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'close')),
    importe_par UUID NOT NULL REFERENCES public.ent_user (id),
    importe_le TIMESTAMPTZ NOT NULL,
    clos_par UUID REFERENCES public.ent_user (id),
    clos_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_comparaison_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_comparaison_calcul_fk FOREIGN KEY (etablissement_id, calcul_id)
        REFERENCES public.ent_paie_calcul (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_comparaison_clos_chk CHECK ((etat = 'close') = (clos_par IS NOT NULL AND clos_le IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_paie_comparaison_une_ouverte_uq
    ON public.ent_paie_comparaison (etablissement_id, calcul_id) WHERE etat = 'ouverte';

CREATE TABLE IF NOT EXISTS public.ent_paie_officiel_bulletin (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    comparaison_id UUID NOT NULL,
    matricule TEXT NOT NULL CHECK (char_length(btrim(matricule)) BETWEEN 1 AND 30),
    salarie_id UUID,
    etat TEXT NOT NULL CHECK (etat IN ('rapproche', 'quarantaine')),
    brut_centimes BIGINT NOT NULL,
    net_social_centimes BIGINT NOT NULL,
    net_imposable_centimes BIGINT NOT NULL,
    pas_centimes BIGINT NOT NULL,
    net_a_payer_centimes BIGINT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_officiel_bulletin_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_officiel_bulletin_matricule_uq UNIQUE (etablissement_id, comparaison_id, matricule),
    CONSTRAINT ent_paie_officiel_bulletin_comparaison_fk FOREIGN KEY (etablissement_id, comparaison_id)
        REFERENCES public.ent_paie_comparaison (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_officiel_bulletin_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_officiel_bulletin_rapprochement_chk CHECK ((etat = 'rapproche') = (salarie_id IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_paie_officiel_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    officiel_bulletin_id UUID NOT NULL,
    rubrique TEXT NOT NULL CHECK (rubrique ~ '^[a-z][a-z0-9_]{2,59}$'),
    base_centimes BIGINT NOT NULL,
    montant_sal_centimes BIGINT NOT NULL,
    montant_pat_centimes BIGINT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_officiel_ligne_uq UNIQUE (etablissement_id, officiel_bulletin_id, rubrique),
    CONSTRAINT ent_paie_officiel_ligne_bulletin_fk FOREIGN KEY (etablissement_id, officiel_bulletin_id)
        REFERENCES public.ent_paie_officiel_bulletin (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_paie_ecart (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    comparaison_id UUID NOT NULL,
    matricule TEXT NOT NULL CHECK (char_length(btrim(matricule)) BETWEEN 1 AND 30),
    salarie_id UUID,
    -- K-RH1 (net à payer), K-RH2 (lignes), K-RH3 (brut, net social, net imposable, PAS), ou bulletin absent d'un côté.
    critere TEXT NOT NULL CHECK (critere IN ('K-RH1', 'K-RH2', 'K-RH3', 'manquant_officiel', 'quarantaine')),
    -- Champ ou rubrique comparés ; vide pour un bulletin manquant ou en quarantaine.
    champ TEXT NOT NULL DEFAULT '' CHECK (champ = '' OR champ ~ '^[a-z][a-z0-9_.]{2,70}$'),
    valeur_scolia BIGINT,
    valeur_officielle BIGINT,
    ecart_centimes BIGINT,
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'explique')),
    explication TEXT CHECK (explication IS NULL OR char_length(btrim(explication)) BETWEEN 10 AND 500),
    explique_par UUID REFERENCES public.ent_user (id),
    explique_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_ecart_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_ecart_uq UNIQUE (etablissement_id, comparaison_id, matricule, critere, champ),
    CONSTRAINT ent_paie_ecart_comparaison_fk FOREIGN KEY (etablissement_id, comparaison_id)
        REFERENCES public.ent_paie_comparaison (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_paie_ecart_explication_chk CHECK (
        (etat = 'explique') = (explication IS NOT NULL AND explique_par IS NOT NULL AND explique_le IS NOT NULL))
);

-- Ajout seul : ce qui a été importé ne se modifie ni ne se supprime.
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_paie_officiel_bulletin', 'ent_paie_officiel_ligne']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul()',
                       t || '_sans_truncate', t);
    END LOOP;
END $$;

-- Écart : seule l'explication se pose, une fois (ouvert → expliqué) ; jamais supprimé.
CREATE OR REPLACE FUNCTION public.ent_trg_paie_ecart_garde() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'TRUNCATE' OR TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'écart de comparaison : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.comparaison_id IS DISTINCT FROM OLD.comparaison_id OR NEW.matricule IS DISTINCT FROM OLD.matricule
       OR NEW.salarie_id IS DISTINCT FROM OLD.salarie_id OR NEW.critere IS DISTINCT FROM OLD.critere
       OR NEW.champ IS DISTINCT FROM OLD.champ OR NEW.valeur_scolia IS DISTINCT FROM OLD.valeur_scolia
       OR NEW.valeur_officielle IS DISTINCT FROM OLD.valeur_officielle OR NEW.ecart_centimes IS DISTINCT FROM OLD.ecart_centimes THEN
        RAISE EXCEPTION 'écart de comparaison : seul l''explication se pose' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat <> 'ouvert' THEN
        RAISE EXCEPTION 'écart de comparaison : déjà expliqué' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_paie_ecart_garde ON public.ent_paie_ecart;
CREATE TRIGGER ent_paie_ecart_garde BEFORE UPDATE OR DELETE ON public.ent_paie_ecart
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_paie_ecart_garde();
DROP TRIGGER IF EXISTS ent_paie_ecart_sans_truncate ON public.ent_paie_ecart;
CREATE TRIGGER ent_paie_ecart_sans_truncate BEFORE TRUNCATE ON public.ent_paie_ecart
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_paie_ecart_garde();

-- Comparaison : ouverte → close seulement ; l'identité ne change pas ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_trg_paie_comparaison_garde() RETURNS trigger
    LANGUAGE plpgsql
    SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'TRUNCATE' OR TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'comparaison de paie : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.calcul_id IS DISTINCT FROM OLD.calcul_id OR NEW.source_libelle IS DISTINCT FROM OLD.source_libelle
       OR NEW.importe_par IS DISTINCT FROM OLD.importe_par OR NEW.importe_le IS DISTINCT FROM OLD.importe_le THEN
        RAISE EXCEPTION 'comparaison de paie : l''identité ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat <> 'ouverte' OR NEW.etat <> 'close' THEN
        RAISE EXCEPTION 'comparaison de paie : seule la clôture d''une comparaison ouverte est permise' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_paie_comparaison_garde ON public.ent_paie_comparaison;
CREATE TRIGGER ent_paie_comparaison_garde BEFORE UPDATE OR DELETE ON public.ent_paie_comparaison
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_paie_comparaison_garde();
DROP TRIGGER IF EXISTS ent_paie_comparaison_sans_truncate ON public.ent_paie_comparaison;
CREATE TRIGGER ent_paie_comparaison_sans_truncate BEFORE TRUNCATE ON public.ent_paie_comparaison
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_paie_comparaison_garde();

SELECT ent_rls_poser(ARRAY['ent_paie_comparaison', 'ent_paie_officiel_bulletin', 'ent_paie_officiel_ligne', 'ent_paie_ecart']);
