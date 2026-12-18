-- 2775 — Socle 38 examens, lot EX16 « centre d'examen, pilotage, traçabilité » (`38_EXAMENS.md` ; EXA-400 à 406, EXA-484, EXA-485).
--
-- Un établissement centre d'examen reçoit des listes de l'autorité (F38-2) : candidats extérieurs et surveillants convoqués. Les sujets
-- nationaux restent hors ScolIA (reçus sous pli) ; on trace seulement la réception, le coffre, l'ouverture et la remise des copies.
-- 1. `ent_exa_centre_candidat` : candidat extérieur, données minimales (numéro, nom, prénom), jamais de compte. Supprimable seulement
--    après la fin de la session (purge, EXA-406).
-- 2. `ent_exa_centre_surveillant` : surveillant convoqué par l'autorité (personnel de l'établissement ou extérieur). Même purge.
-- 3. `ent_exa_centre_reception` : sujets nationaux reçus (heure, coffre, deux témoins). Ajout seul.
-- 4. `ent_exa_centre_ouverture` : ouverture des enveloppes (heure, deux témoins, scellés intacts, observation). Exige la réception. Ajout seul.
-- 5. `ent_exa_centre_bordereau` : remise des copies (nombre, remis à). Exige l'ouverture. Ajout seul.
-- 6. `ent_exa_purge_rapport` : rapport de purge (EXA-484), nombres seulement, jamais d'identité. Ajout seul.
-- 7. `ent_exa_amenagement_lecture` : journal de lecture des décisions d'aménagement (EXA-485). Ajout seul.
-- Additive et rejouable ; RLS ; aucune colonne JSON, tableau ni BYTEA.

CREATE TABLE IF NOT EXISTS public.ent_exa_centre_candidat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (char_length(btrim(numero)) BETWEEN 1 AND 30),
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 80),
    prenom TEXT NOT NULL CHECK (char_length(btrim(prenom)) BETWEEN 1 AND 80),
    recu_par UUID NOT NULL,
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_centre_candidat_uq UNIQUE (etablissement_id, session_id, numero),
    CONSTRAINT ent_exa_centre_candidat_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_exa_session (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_centre_surveillant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    user_id UUID,
    nom TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 80),
    prenom TEXT NOT NULL CHECK (char_length(btrim(prenom)) BETWEEN 1 AND 80),
    recu_par UUID NOT NULL,
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_centre_surveillant_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_exa_session (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_centre_surveillant_nom_uq
    ON public.ent_exa_centre_surveillant (etablissement_id, session_id, lower(btrim(nom)), lower(btrim(prenom)));

CREATE TABLE IF NOT EXISTS public.ent_exa_centre_reception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    recu_le TIMESTAMPTZ NOT NULL,
    coffre TEXT NOT NULL CHECK (char_length(btrim(coffre)) BETWEEN 1 AND 80),
    temoin_1 UUID NOT NULL,
    temoin_2 UUID NOT NULL,
    enregistre_par UUID NOT NULL,
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_centre_reception_temoins_chk CHECK (temoin_1 <> temoin_2),
    CONSTRAINT ent_exa_centre_reception_uq UNIQUE (etablissement_id, epreuve_id),
    CONSTRAINT ent_exa_centre_reception_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_centre_ouverture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    ouverte_le TIMESTAMPTZ NOT NULL,
    temoin_1 UUID NOT NULL,
    temoin_2 UUID NOT NULL,
    scelles_intacts BOOLEAN NOT NULL,
    observation TEXT CHECK (observation IS NULL OR char_length(btrim(observation)) BETWEEN 1 AND 300),
    enregistre_par UUID NOT NULL,
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_centre_ouverture_temoins_chk CHECK (temoin_1 <> temoin_2),
    -- Des scellés abîmés s'expliquent : l'observation est obligatoire.
    CONSTRAINT ent_exa_centre_ouverture_scelles_chk CHECK (scelles_intacts OR observation IS NOT NULL),
    CONSTRAINT ent_exa_centre_ouverture_uq UNIQUE (etablissement_id, epreuve_id),
    CONSTRAINT ent_exa_centre_ouverture_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_centre_bordereau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    remis_le TIMESTAMPTZ NOT NULL,
    nombre_copies INTEGER NOT NULL CHECK (nombre_copies BETWEEN 0 AND 5000),
    remis_a TEXT NOT NULL CHECK (char_length(btrim(remis_a)) BETWEEN 1 AND 120),
    enregistre_par UUID NOT NULL,
    enregistre_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_centre_bordereau_uq UNIQUE (etablissement_id, epreuve_id),
    CONSTRAINT ent_exa_centre_bordereau_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_purge_rapport (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    candidats INTEGER NOT NULL CHECK (candidats >= 0),
    surveillants INTEGER NOT NULL CHECK (surveillants >= 0),
    purgee_par UUID NOT NULL,
    purgee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_purge_rapport_uq UNIQUE (etablissement_id, session_id),
    CONSTRAINT ent_exa_purge_rapport_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_exa_session (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_amenagement_lecture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    decision_id UUID NOT NULL,
    lecteur_id UUID NOT NULL,
    lu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_amenagement_lecture_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.ent_exa_amenagement_decision (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_amenagement_lecture_decision_idx
    ON public.ent_exa_amenagement_lecture (etablissement_id, decision_id, lu_le DESC);

-- Les listes reçues de l'autorité ne se modifient pas ; elles ne se suppriment qu'une fois la session terminée (EXA-406).
CREATE OR REPLACE FUNCTION public.ent_exa_centre_liste_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE fin DATE;
BEGIN
    IF TG_OP <> 'DELETE' THEN
        RAISE EXCEPTION '% : une liste reçue ne se modifie pas', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    SELECT s.au INTO fin FROM public.ent_exa_session s WHERE s.etablissement_id = OLD.etablissement_id AND s.id = OLD.session_id;
    IF fin IS NULL OR fin >= public.ent_aujourdhui_etab(OLD.etablissement_id) THEN
        RAISE EXCEPTION '% : la purge n''est possible qu''après la fin de la session', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN OLD;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_centre_candidat_garde_trg ON public.ent_exa_centre_candidat;
CREATE TRIGGER ent_exa_centre_candidat_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_centre_candidat
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_centre_liste_garde();
DROP TRIGGER IF EXISTS ent_exa_centre_surveillant_garde_trg ON public.ent_exa_centre_surveillant;
CREATE TRIGGER ent_exa_centre_surveillant_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_centre_surveillant
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_centre_liste_garde();

-- La chaîne des sujets nationaux : réception, puis ouverture, puis remise des copies (jamais dans le désordre).
CREATE OR REPLACE FUNCTION public.ent_exa_centre_chaine() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE ok BOOLEAN;
BEGIN
    IF TG_TABLE_NAME = 'ent_exa_centre_ouverture' THEN
        SELECT EXISTS (SELECT 1 FROM public.ent_exa_centre_reception r WHERE r.etablissement_id = NEW.etablissement_id AND r.epreuve_id = NEW.epreuve_id
                          AND r.recu_le <= NEW.ouverte_le) INTO ok;
        IF NOT ok THEN
            RAISE EXCEPTION 'ent_exa_centre_ouverture : les sujets doivent avoir été reçus avant leur ouverture' USING ERRCODE = '23514';
        END IF;
    ELSE
        SELECT EXISTS (SELECT 1 FROM public.ent_exa_centre_ouverture o WHERE o.etablissement_id = NEW.etablissement_id AND o.epreuve_id = NEW.epreuve_id
                          AND o.ouverte_le <= NEW.remis_le) INTO ok;
        IF NOT ok THEN
            RAISE EXCEPTION 'ent_exa_centre_bordereau : les enveloppes doivent avoir été ouvertes avant la remise des copies' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_centre_ouverture_chaine_trg ON public.ent_exa_centre_ouverture;
CREATE TRIGGER ent_exa_centre_ouverture_chaine_trg BEFORE INSERT ON public.ent_exa_centre_ouverture
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_centre_chaine();
DROP TRIGGER IF EXISTS ent_exa_centre_bordereau_chaine_trg ON public.ent_exa_centre_bordereau;
CREATE TRIGGER ent_exa_centre_bordereau_chaine_trg BEFORE INSERT ON public.ent_exa_centre_bordereau
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_centre_chaine();

-- Ajout seul : la chaîne des sujets, le rapport de purge et le journal de lecture ne se réécrivent jamais.
CREATE OR REPLACE FUNCTION public.ent_exa_ex16_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP USING ERRCODE = '23514';
END;
$$;
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_exa_centre_reception', 'ent_exa_centre_ouverture', 'ent_exa_centre_bordereau',
                             'ent_exa_purge_rapport', 'ent_exa_amenagement_lecture'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_ajout_seul', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ex16_ajout_seul()', t || '_ajout_seul', t);
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT EXECUTE FUNCTION public.ent_exa_ex16_ajout_seul()', t || '_truncate', t);
    END LOOP;
END $$;

SELECT public.ent_rls_poser(ARRAY['ent_exa_centre_candidat', 'ent_exa_centre_surveillant', 'ent_exa_centre_reception', 'ent_exa_centre_ouverture',
                                  'ent_exa_centre_bordereau', 'ent_exa_purge_rapport', 'ent_exa_amenagement_lecture']);
