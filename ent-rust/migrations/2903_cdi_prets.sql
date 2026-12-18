-- 2903 — Socle 45 (CDI), lot BIB2 : prêts et leurs faits (`45_CDI.md` §10, §25, R-CDI1, R-CDI2, R-CDI23).
-- Un prêt est un fait daté. Le lien nominatif emprunteur ↔ exemplaire est délié N jours après le retour
-- (`emprunteur_personne_id` passe à NULL, `delie_le` est posé) ; la catégorie, l'exemplaire et les dates restent
-- pour la statistique. Les faits n'ont **aucune** colonne d'emprunteur : ils ne rendent jamais le lien après déliement.
-- Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_pret (
    id                      UUID PRIMARY KEY,
    etablissement_id        UUID NOT NULL,
    exemplaire_id           UUID NOT NULL,
    emprunteur_personne_id  UUID REFERENCES public.ent_personne (id),
    categorie_id            UUID NOT NULL,
    origine                 TEXT NOT NULL DEFAULT 'comptoir',
    etat                    TEXT NOT NULL DEFAULT 'ouvert',
    ouvert_le               TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouvert_par              UUID,
    echeance                DATE NOT NULL,
    prolongations           INTEGER NOT NULL DEFAULT 0,
    derogation_motif        TEXT,
    rendu_le                TIMESTAMPTZ,
    rendu_par               UUID,
    etat_retour             TEXT,
    delie_le                TIMESTAMPTZ,
    version                 INTEGER NOT NULL DEFAULT 1,
    cree_le                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pret_origine_chk CHECK (origine IN ('comptoir', 'mobile', 'serie', 'internat', 'campagne_manuel', 'reprise')),
    CONSTRAINT ent_pret_etat_chk CHECK (etat IN ('ouvert', 'rendu', 'perdu', 'sans_suite')),
    CONSTRAINT ent_pret_etat_retour_chk CHECK (etat_retour IS NULL OR etat_retour IN ('neuf', 'bon', 'use', 'abime', 'hors_service')),
    CONSTRAINT ent_pret_ouvert_chk CHECK ((etat = 'ouvert') = (rendu_le IS NULL) OR etat IN ('perdu', 'sans_suite')),
    CONSTRAINT ent_pret_delie_chk CHECK (delie_le IS NULL OR emprunteur_personne_id IS NULL),
    -- Un prêt ouvert a toujours un emprunteur.
    CONSTRAINT ent_pret_emprunteur_chk CHECK (etat <> 'ouvert' OR emprunteur_personne_id IS NOT NULL),
    CONSTRAINT ent_pret_prolongations_chk CHECK (prolongations BETWEEN 0 AND 10),
    CONSTRAINT ent_pret_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pret_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id),
    CONSTRAINT ent_pret_categorie_fkey FOREIGN KEY (etablissement_id, categorie_id)
        REFERENCES public.ent_pret_categorie (etablissement_id, id)
);
-- Un exemplaire n'a qu'un prêt ouvert à la fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pret_exemplaire_ouvert_uq ON public.ent_pret (etablissement_id, exemplaire_id) WHERE etat = 'ouvert';
CREATE INDEX IF NOT EXISTS ent_pret_emprunteur_idx ON public.ent_pret (etablissement_id, emprunteur_personne_id) WHERE emprunteur_personne_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_pret_echeance_idx ON public.ent_pret (etablissement_id, echeance) WHERE etat = 'ouvert';

CREATE TABLE IF NOT EXISTS public.ent_pret_fait (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    pret_id           UUID,
    exemplaire_id     UUID NOT NULL,
    a                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    type              TEXT NOT NULL,
    acteur_user_id    UUID,
    motif             TEXT,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pret_fait_type_chk CHECK (type IN (
        'ouverture', 'prolongation', 'retour', 'derogation', 'retour_sans_pret', 'perte', 'annulation')),
    CONSTRAINT ent_pret_fait_pret_fkey FOREIGN KEY (etablissement_id, pret_id)
        REFERENCES public.ent_pret (etablissement_id, id),
    CONSTRAINT ent_pret_fait_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_pret_fait_pret_idx ON public.ent_pret_fait (etablissement_id, pret_id);

DROP TRIGGER IF EXISTS ent_pret_fait_ajout_seul ON public.ent_pret_fait;
CREATE TRIGGER ent_pret_fait_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_pret_fait
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cdi_ajout_seul();

-- Un prêt ne se supprime pas. Identité figée ; un prêt clos ne change plus, sauf le déliement (R-CDI2) qui retire
-- l'emprunteur et pose `delie_le`, une seule fois.
CREATE OR REPLACE FUNCTION public.ent_trg_pret_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'CDI : un prêt ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.exemplaire_id, NEW.categorie_id, NEW.origine, NEW.ouvert_le, NEW.cree_le)
       IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.exemplaire_id, OLD.categorie_id, OLD.origine, OLD.ouvert_le, OLD.cree_le) THEN
        RAISE EXCEPTION 'CDI : identité, exemplaire et catégorie d''un prêt sont figés' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.etat <> 'ouvert' THEN
        -- Prêt clos : seul le déliement s'écrit.
        IF OLD.delie_le IS NULL AND NEW.delie_le IS NOT NULL AND NEW.emprunteur_personne_id IS NULL
           AND (NEW.etat, NEW.echeance, NEW.rendu_le, NEW.etat_retour, NEW.prolongations)
               IS NOT DISTINCT FROM (OLD.etat, OLD.echeance, OLD.rendu_le, OLD.etat_retour, OLD.prolongations) THEN
            RETURN NEW;
        END IF;
        -- Un prêt perdu se clôt ensuite « sans suite » ou se retrouve : écriture de l'état seul, par l'application.
        IF OLD.etat = 'perdu' AND OLD.delie_le IS NULL AND NEW.delie_le IS NULL
           AND NEW.emprunteur_personne_id IS NOT DISTINCT FROM OLD.emprunteur_personne_id THEN
            RETURN NEW;
        END IF;
        RAISE EXCEPTION 'CDI : un prêt clos ne se modifie plus (seul le déliement s''écrit)' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_pret_garde ON public.ent_pret;
CREATE TRIGGER ent_pret_garde BEFORE UPDATE OR DELETE ON public.ent_pret
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pret_garde();

SELECT ent_rls_poser(ARRAY['ent_pret', 'ent_pret_fait']);
