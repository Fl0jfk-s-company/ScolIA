-- Socle 14 (accueil, sorties et sûreté), lot AC2 « remise d'un élève à une personne » — migration 2281 (plage 2280–2299).
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md §3 (R-AC9 à R-AC12) ; livraison : docs/socles/14_ACCUEIL_SURETE_AC2_LIVRAISON.md.
--
-- `ent_accueil_remise` : chaque remise d'un élève à une personne à l'accueil (fin de journée, sortie anticipée…), et chaque
-- remise REFUSÉE (interdiction, personne non autorisée) : un refus est un fait de sûreté à garder. Ajout seul (la fonction
-- `ent_accueil_ajout_seul` de 2280), TRUNCATE interdit, RLS. La vérification elle-même n'est pas ici : elle vient de la
-- fonction unique `ent_internat_remise` (socle 4, une seule règle pour tous les socles). Aucune donnée de santé, aucune
-- colonne JSON (D-036), aucun BYTEA (E5). Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_accueil_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    personne_id UUID NOT NULL,
    issue TEXT NOT NULL,
    -- Verdict de la règle unique de remise : autorisee, interdite, sans_cible, non_autorisee.
    verdict TEXT NOT NULL,
    relation TEXT,
    motif TEXT NOT NULL,
    -- La pièce d'identité de la personne a été vue (oui / non), jamais de numéro ni de copie.
    piece_verifiee BOOLEAN NOT NULL,
    jour DATE NOT NULL,
    a TIMESTAMPTZ NOT NULL,
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_remise_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_accueil_remise_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id),
    CONSTRAINT ent_accueil_remise_issue_chk CHECK (issue IN ('remis', 'refuse')),
    CONSTRAINT ent_accueil_remise_verdict_chk CHECK (verdict IN ('autorisee', 'interdite', 'sans_cible', 'non_autorisee')),
    CONSTRAINT ent_accueil_remise_motif_chk CHECK (motif IN (
        'fin_de_journee', 'sortie_anticipee', 'rendez_vous', 'maladie_famille', 'autre')),
    CONSTRAINT ent_accueil_remise_relation_chk CHECK (relation IS NULL OR char_length(relation) <= 80),
    -- Une remise n'a lieu qu'après un verdict favorable et une pièce vue ; tout autre verdict est un refus.
    CONSTRAINT ent_accueil_remise_coherence_chk CHECK (
        (issue = 'remis' AND verdict = 'autorisee' AND piece_verifiee)
        OR (issue = 'refuse' AND verdict <> 'autorisee'))
);
CREATE INDEX IF NOT EXISTS ent_accueil_remise_eleve_idx
    ON public.ent_accueil_remise (etablissement_id, eleve_id, a DESC);
CREATE INDEX IF NOT EXISTS ent_accueil_remise_jour_idx
    ON public.ent_accueil_remise (etablissement_id, a DESC);

DROP TRIGGER IF EXISTS ent_accueil_remise_ajout_seul ON public.ent_accueil_remise;
CREATE TRIGGER ent_accueil_remise_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_accueil_remise
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();
DROP TRIGGER IF EXISTS ent_accueil_remise_sans_truncate ON public.ent_accueil_remise;
CREATE TRIGGER ent_accueil_remise_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_remise
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_accueil_remise']);
