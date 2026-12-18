-- 4400 — Socle 44, lot M1 : inventaire, prêts et retours, demandes d'intervention (conception 44 §6 à §8).
-- Un bien a une étiquette unique par établissement ; un seul prêt ouvert par bien (R-M2) ; l'emprunteur est un élève OU un
-- agent (R-M5) ; le journal et le suivi des interventions sont en ajout seul (R-M4) ; un bien se réforme, il ne se supprime
-- pas (R-M10). Aucun montant, aucun motif, aucune donnée de santé. Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_bien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    etiquette TEXT NOT NULL CHECK (char_length(etiquette) BETWEEN 1 AND 60),
    categorie TEXT NOT NULL CHECK (categorie IN
        ('informatique', 'audiovisuel', 'manuel', 'cle', 'sport', 'laboratoire', 'mobilier', 'autre')),
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 200),
    numero_serie TEXT CHECK (numero_serie IS NULL OR char_length(numero_serie) <= 100),
    acquis_le DATE,
    lieu_libelle TEXT CHECK (lieu_libelle IS NULL OR char_length(lieu_libelle) <= 120),
    etat TEXT NOT NULL DEFAULT 'en_service' CHECK (etat IN ('en_service', 'en_reparation', 'perdu', 'reforme')),
    version INTEGER NOT NULL DEFAULT 1,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_bien_etiquette_uq UNIQUE (etablissement_id, etiquette),
    CONSTRAINT ent_materiel_bien_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_pret (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    eleve_id UUID,
    user_id UUID,
    debut DATE NOT NULL,
    retour_prevu DATE NOT NULL,
    retour_le DATE,
    etat_depart TEXT CHECK (etat_depart IS NULL OR char_length(etat_depart) <= 200),
    etat_retour TEXT CHECK (etat_retour IS NULL OR char_length(etat_retour) <= 200),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_pret_emprunteur_chk CHECK ((eleve_id IS NULL) <> (user_id IS NULL)),
    CONSTRAINT ent_materiel_pret_dates_chk CHECK (retour_prevu >= debut AND (retour_le IS NULL OR retour_le >= debut)),
    CONSTRAINT ent_materiel_pret_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_materiel_pret_ouvert_uq
    ON public.ent_materiel_pret (etablissement_id, bien_id) WHERE retour_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_materiel_pret_eleve_idx
    ON public.ent_materiel_pret (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_materiel_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('cree', 'prete', 'rendu', 'etat_change')),
    detail TEXT CHECK (detail IS NULL OR char_length(detail) <= 200),
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_journal_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_journal_idx ON public.ent_materiel_journal (etablissement_id, bien_id, cree_le);
DROP TRIGGER IF EXISTS ent_materiel_journal_immuable ON public.ent_materiel_journal;
CREATE TRIGGER ent_materiel_journal_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_materiel_intervention (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID,
    lieu_libelle TEXT CHECK (lieu_libelle IS NULL OR char_length(lieu_libelle) <= 120),
    demandeur_user_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('panne', 'besoin', 'securite')),
    urgence TEXT NOT NULL DEFAULT 'normale' CHECK (urgence IN ('basse', 'normale', 'haute')),
    description TEXT NOT NULL CHECK (char_length(description) BETWEEN 1 AND 1000),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'en_cours', 'resolue', 'refusee')),
    version INTEGER NOT NULL DEFAULT 1,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_intervention_cible_chk CHECK (bien_id IS NOT NULL OR lieu_libelle IS NOT NULL),
    CONSTRAINT ent_materiel_intervention_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_materiel_intervention_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_intervention_file_idx
    ON public.ent_materiel_intervention (etablissement_id, etat, urgence, cree_le);

CREATE TABLE IF NOT EXISTS public.ent_materiel_intervention_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    intervention_id UUID NOT NULL,
    vers_etat TEXT NOT NULL CHECK (vers_etat IN ('ouverte', 'en_cours', 'resolue', 'refusee')),
    note TEXT CHECK (note IS NULL OR char_length(note) <= 1000),
    par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_intervention_suivi_fk FOREIGN KEY (etablissement_id, intervention_id)
        REFERENCES public.ent_materiel_intervention (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_intervention_suivi_idx
    ON public.ent_materiel_intervention_suivi (etablissement_id, intervention_id, cree_le);
DROP TRIGGER IF EXISTS ent_materiel_intervention_suivi_immuable ON public.ent_materiel_intervention_suivi;
CREATE TRIGGER ent_materiel_intervention_suivi_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_intervention_suivi
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_materiel_bien', 'ent_materiel_pret', 'ent_materiel_journal',
    'ent_materiel_intervention', 'ent_materiel_intervention_suivi']);
