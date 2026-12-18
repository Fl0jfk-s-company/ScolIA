-- Socle 7 (documents), lot D10 « registre du courrier » — migration 3708 (plage 3700–3709 du socle 7).
-- Réf. : docs/socles/07_DOCUMENTS.md §8.11, §14.10 (DCT-115 à DCT-120), D62 (courrier « au proviseur »), D70 ;
-- livraison : docs/socles/07_DOCUMENTS_D10_LIVRAISON.md.
--
-- Contenu :
--   1. `ent_doc_courrier_compteur` : dernier rang attribué par établissement, sens (arrivée / départ) et année civile.
--      Le numéro d'ordre ne se réutilise jamais, sans trou sous concurrence (une seule ligne mise à jour par numéro) ;
--   2. `ent_doc_courrier` : une ligne par courrier. Un courrier ne se supprime jamais et ne change que par des gestes
--      uniques et ordonnés : affectation (tant que l'arrivée est « à traiter »), suite (à traiter → traité → classé),
--      jonction du scan, jonction de l'avis de réception d'un recommandé ;
--   3. `ent_doc_courrier_suivi` : journal d'ajout seul de ces gestes (qui, quoi, quand).
--
-- Le registre ne porte que l'objet du courrier en quelques mots et le correspondant : jamais le contenu (le scan est un
-- document de la brique, avec sa sensibilité). Sensibilité C1 à C3 seulement : un courrier qui exigerait C4 n'est pas
-- enregistré (§17). D-036 : ni JSON, ni tableau, ni BYTEA ; aucune date « du jour » en base (le service passe le jour de
-- l'établissement). Additive et rejouable. Relations qualifiées `public.`.

-- ───────────────────────── 1. Compteurs ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_doc_courrier_compteur (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sens TEXT NOT NULL CHECK (sens IN ('arrivee', 'depart')),
    annee INT NOT NULL CHECK (annee BETWEEN 2000 AND 2100),
    dernier INT NOT NULL CHECK (dernier >= 1),
    PRIMARY KEY (etablissement_id, sens, annee)
);

-- ───────────────────────── 2. Courriers ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_doc_courrier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sens TEXT NOT NULL CHECK (sens IN ('arrivee', 'depart')),
    annee INT NOT NULL CHECK (annee BETWEEN 2000 AND 2100),
    rang INT NOT NULL CHECK (rang >= 1),
    -- Numéro affiché, ex. « A-2026-0001 » (arrivée) ou « D-2026-0001 » (départ).
    numero TEXT NOT NULL CHECK (numero ~ '^[AD]-[0-9]{4}-[0-9]{4,}$'),
    -- Jour de réception (arrivée) ou d'envoi (départ), jour de l'établissement.
    date_courrier DATE NOT NULL,
    correspondant TEXT NOT NULL CHECK (char_length(btrim(correspondant)) BETWEEN 1 AND 200),
    objet TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 1 AND 300),
    sensibilite TEXT NOT NULL CHECK (sensibilite IN ('C1', 'C2', 'C3')),
    -- Scan (arrivée) ou document émis (départ) ; un seul rattachement, jamais retiré.
    document_id UUID,
    affecte_a_user_id UUID REFERENCES public.ent_user (id),
    service TEXT CHECK (service IS NULL OR char_length(btrim(service)) BETWEEN 1 AND 80),
    suite TEXT NOT NULL DEFAULT 'a_traiter' CHECK (suite IN ('a_traiter', 'traite', 'classe')),
    traite_le TIMESTAMPTZ,
    envoi_mode TEXT CHECK (envoi_mode IS NULL OR envoi_mode IN ('lettre', 'recommande_ar', 'remise', 'electronique')),
    recommande_numero TEXT CHECK (recommande_numero IS NULL OR recommande_numero ~ '^[A-Za-z0-9 -]{4,40}$'),
    ar_document_id UUID,
    ar_recu_le DATE,
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_doc_courrier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_doc_courrier_numero_uq UNIQUE (etablissement_id, sens, annee, rang),
    CONSTRAINT ent_doc_courrier_document_cfk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_doc_courrier_ar_cfk FOREIGN KEY (etablissement_id, ar_document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    -- Un départ se décrit par son mode d'envoi ; une arrivée n'en porte pas.
    CONSTRAINT ent_doc_courrier_mode_chk CHECK ((sens = 'depart') = (envoi_mode IS NOT NULL)),
    -- Le numéro de recommandé et l'avis de réception n'existent que pour un recommandé avec accusé.
    CONSTRAINT ent_doc_courrier_recommande_chk CHECK (
        (envoi_mode = 'recommande_ar') = (recommande_numero IS NOT NULL)
        AND (envoi_mode = 'recommande_ar' OR (ar_document_id IS NULL AND ar_recu_le IS NULL))),
    -- L'avis de réception : le document et la date vont ensemble.
    CONSTRAINT ent_doc_courrier_ar_chk CHECK ((ar_document_id IS NULL) = (ar_recu_le IS NULL)),
    -- Affectation et suite : propres à l'arrivée ; un départ est « classé » dès son enregistrement.
    CONSTRAINT ent_doc_courrier_depart_chk CHECK (
        sens = 'arrivee' OR (affecte_a_user_id IS NULL AND service IS NULL AND suite = 'classe')),
    CONSTRAINT ent_doc_courrier_suite_chk CHECK ((suite = 'a_traiter') = (traite_le IS NULL)),
    CONSTRAINT ent_doc_courrier_numero_coherent_chk CHECK (
        numero = (CASE WHEN sens = 'arrivee' THEN 'A' ELSE 'D' END) || '-' || annee::text || '-' || lpad(rang::text, 4, '0'))
);
CREATE INDEX IF NOT EXISTS ent_doc_courrier_date_idx
    ON public.ent_doc_courrier (etablissement_id, sens, date_courrier DESC);
CREATE INDEX IF NOT EXISTS ent_doc_courrier_a_traiter_idx
    ON public.ent_doc_courrier (etablissement_id, date_courrier) WHERE sens = 'arrivee' AND suite = 'a_traiter';
CREATE INDEX IF NOT EXISTS ent_doc_courrier_affecte_idx
    ON public.ent_doc_courrier (etablissement_id, affecte_a_user_id) WHERE affecte_a_user_id IS NOT NULL;

-- ───────────────────────── 3. Suivi (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_doc_courrier_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    courrier_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('enregistre', 'affecte', 'traite', 'classe', 'scan_joint', 'ar_recu')),
    acteur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cible_user_id UUID REFERENCES public.ent_user (id),
    service TEXT CHECK (service IS NULL OR char_length(btrim(service)) BETWEEN 1 AND 80),
    le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_doc_courrier_suivi_courrier_cfk FOREIGN KEY (etablissement_id, courrier_id)
        REFERENCES public.ent_doc_courrier (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_doc_courrier_suivi_idx
    ON public.ent_doc_courrier_suivi (etablissement_id, courrier_id, le);

-- ───────────────────────── 4. Gardes ─────────────────────────
-- Un compteur ne fait que monter, d'un en un ; il ne se supprime pas.
CREATE OR REPLACE FUNCTION public.ent_doc_courrier_compteur_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_doc_courrier_compteur : un compteur ne se supprime pas' USING ERRCODE = '42501';
    END IF;
    IF NEW.dernier <> OLD.dernier + 1
       OR (NEW.etablissement_id, NEW.sens, NEW.annee) IS DISTINCT FROM (OLD.etablissement_id, OLD.sens, OLD.annee) THEN
        RAISE EXCEPTION 'ent_doc_courrier_compteur : le rang monte d''un en un, sans retour' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_doc_courrier_compteur_garde ON public.ent_doc_courrier_compteur;
CREATE TRIGGER ent_doc_courrier_compteur_garde BEFORE UPDATE OR DELETE ON public.ent_doc_courrier_compteur
    FOR EACH ROW EXECUTE FUNCTION public.ent_doc_courrier_compteur_garde();

-- Un courrier : jamais supprimé ; tout est figé sauf quatre gestes ordonnés.
CREATE OR REPLACE FUNCTION public.ent_doc_courrier_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_doc_courrier : un courrier ne se supprime pas (registre en ajout)' USING ERRCODE = '42501';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.sens, NEW.annee, NEW.rang, NEW.numero, NEW.date_courrier, NEW.correspondant,
        NEW.objet, NEW.sensibilite, NEW.envoi_mode, NEW.recommande_numero, NEW.cree_par, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.sens, OLD.annee, OLD.rang, OLD.numero, OLD.date_courrier, OLD.correspondant,
        OLD.objet, OLD.sensibilite, OLD.envoi_mode, OLD.recommande_numero, OLD.cree_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'ent_doc_courrier : seuls l''affectation, la suite et les pièces jointes évoluent' USING ERRCODE = '42501';
    END IF;
    -- Le scan et l'avis de réception se joignent une fois et ne se retirent pas.
    IF OLD.document_id IS NOT NULL AND NEW.document_id IS DISTINCT FROM OLD.document_id THEN
        RAISE EXCEPTION 'ent_doc_courrier : le document rattaché ne change pas' USING ERRCODE = '42501';
    END IF;
    IF OLD.ar_document_id IS NOT NULL
       AND (NEW.ar_document_id, NEW.ar_recu_le) IS DISTINCT FROM (OLD.ar_document_id, OLD.ar_recu_le) THEN
        RAISE EXCEPTION 'ent_doc_courrier : l''avis de réception ne change pas' USING ERRCODE = '42501';
    END IF;
    -- Suite : à traiter → traité → classé, ou à traiter → classé ; jamais de retour ; la date du premier geste reste.
    IF NEW.suite IS DISTINCT FROM OLD.suite THEN
        IF NOT ((OLD.suite = 'a_traiter' AND NEW.suite IN ('traite', 'classe'))
                OR (OLD.suite = 'traite' AND NEW.suite = 'classe')) THEN
            RAISE EXCEPTION 'ent_doc_courrier : la suite ne revient pas en arrière' USING ERRCODE = '42501';
        END IF;
    END IF;
    IF OLD.traite_le IS NOT NULL AND NEW.traite_le IS DISTINCT FROM OLD.traite_le THEN
        RAISE EXCEPTION 'ent_doc_courrier : la date de traitement ne change pas' USING ERRCODE = '42501';
    END IF;
    -- L'affectation ne se change que tant que l'arrivée est à traiter.
    IF (NEW.affecte_a_user_id, NEW.service) IS DISTINCT FROM (OLD.affecte_a_user_id, OLD.service)
       AND OLD.suite <> 'a_traiter' THEN
        RAISE EXCEPTION 'ent_doc_courrier : un courrier traité ne se réaffecte pas' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_doc_courrier_garde ON public.ent_doc_courrier;
CREATE TRIGGER ent_doc_courrier_garde BEFORE UPDATE OR DELETE ON public.ent_doc_courrier
    FOR EACH ROW EXECUTE FUNCTION public.ent_doc_courrier_garde();

CREATE OR REPLACE FUNCTION public.ent_doc_courrier_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul', TG_TABLE_NAME USING ERRCODE = '42501';
END
$$;
DROP TRIGGER IF EXISTS ent_doc_courrier_suivi_ajout_seul ON public.ent_doc_courrier_suivi;
CREATE TRIGGER ent_doc_courrier_suivi_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_doc_courrier_suivi
    FOR EACH ROW EXECUTE FUNCTION public.ent_doc_courrier_ajout_seul();

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_doc_courrier_compteur', 'ent_doc_courrier', 'ent_doc_courrier_suivi']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT '
                       'EXECUTE FUNCTION public.ent_doc_courrier_ajout_seul()', t || '_sans_truncate', t);
    END LOOP;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_doc_courrier_compteur', 'ent_doc_courrier', 'ent_doc_courrier_suivi']);
