-- 2548 — Socle 27, palier G6a : moteur de conservation, première tranche (gels, conservation intermédiaire,
-- échéances, registre des exécutions). Réf. : 27_RGPD_ARCHIVES.md §8.3, §17.2, RGP-177, RGP-178, RGP-232 à
-- RGP-234, RGP-260, RGP-272 à RGP-275, RGP-288 ; R-RG1, R-RG19, R-RG39, R-RG40. Migration additive, sans JSON,
-- tableau ni BYTEA.
--
-- * Aucune de ces tables ne COPIE de donnée métier : elles ne portent que le type et l'identifiant de l'objet
--   racine (E14). Les durées viennent de `cons_regle` (règle VALIDÉE, R-RG1) ; une échéance garde la version de
--   la règle qui l'a produite, un changement de règle n'agit donc pas en silence sur l'existant (R-RG39).
-- * `cons_gel` : un gel bloque tout sort final sur l'objet ; il ne bloque pas le passage en conservation
--   intermédiaire (qui restreint l'accès, sans rien détruire). Un gel levé reste en base (motif et auteur de la
--   levée) ; le journal des gels est en ajout seul, écrit dans la transaction du fait (R-RG40).
-- * `cons_intermediaire` : une ligne ouverte au plus par objet ; « rendu » ferme la ligne (retour à l'utilité
--   courante, CL27-05) sans la supprimer.
-- * `cons_execution` : registre des exécutions du moteur (passage en intermédiaire aujourd'hui ; lots,
--   effacements, purges, rejeu aux lots suivants). C'est le registre rejoué après une restauration (R-RG22).

CREATE TABLE IF NOT EXISTS cons_gel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (motif IN (
        'contentieux', 'recours', 'signalement', 'requisition', 'limitation', 'demande_droit', 'creance')),
    -- Objet qui justifie le gel (la demande de droit, la créance…) : permet de lever AU BON MOMENT, sans
    -- lever le gel posé pour une autre raison sur le même objet.
    reference_id UUID,
    note TEXT CHECK (note IS NULL OR length(btrim(note)) BETWEEN 3 AND 500),
    -- NULL : posé par le système (demande de droit ouverte, socle propriétaire).
    pose_par_compte_id UUID REFERENCES ent_user (id),
    pose_origine TEXT NOT NULL CHECK (pose_origine IN ('personne', 'systeme')),
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    revue_le DATE NOT NULL,
    leve_le TIMESTAMPTZ,
    leve_par_compte_id UUID REFERENCES ent_user (id),
    leve_origine TEXT CHECK (leve_origine IS NULL OR leve_origine IN ('personne', 'systeme')),
    leve_motif TEXT CHECK (leve_motif IS NULL OR length(btrim(leve_motif)) BETWEEN 3 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_gel_id_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cons_gel_pose_coherente CHECK (
        (pose_origine = 'personne' AND pose_par_compte_id IS NOT NULL)
        OR (pose_origine = 'systeme' AND pose_par_compte_id IS NULL)),
    CONSTRAINT cons_gel_levee_coherente CHECK (
        (leve_le IS NULL AND leve_origine IS NULL AND leve_par_compte_id IS NULL AND leve_motif IS NULL)
        OR (leve_le IS NOT NULL AND leve_origine IS NOT NULL AND leve_motif IS NOT NULL
            AND ((leve_origine = 'personne' AND leve_par_compte_id IS NOT NULL)
                 OR (leve_origine = 'systeme' AND leve_par_compte_id IS NULL))))
);
-- Un seul gel ouvert par objet, motif et référence : la pose est idempotente (demande ouverte rejouée).
CREATE UNIQUE INDEX IF NOT EXISTS cons_gel_ouvert_uq
    ON cons_gel (etablissement_id, objet_type, objet_id, motif,
                 COALESCE(reference_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE leve_le IS NULL;
CREATE INDEX IF NOT EXISTS cons_gel_objet_idx ON cons_gel (etablissement_id, objet_type, objet_id);
CREATE INDEX IF NOT EXISTS cons_gel_revue_idx ON cons_gel (etablissement_id, revue_le) WHERE leve_le IS NULL;
CREATE INDEX IF NOT EXISTS cons_gel_reference_idx ON cons_gel (etablissement_id, reference_id)
    WHERE reference_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS cons_gel_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    gel_id UUID NOT NULL,
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    evenement TEXT NOT NULL CHECK (evenement IN ('pose', 'revue_prolongee', 'rappel_revue', 'leve')),
    par_compte_id UUID,
    par_role TEXT CHECK (par_role IS NULL OR length(par_role) <= 60),
    origine TEXT NOT NULL CHECK (origine IN ('personne', 'systeme')),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_gel_journal_gel_fk FOREIGN KEY (etablissement_id, gel_id)
        REFERENCES cons_gel (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS cons_gel_journal_gel_idx ON cons_gel_journal (etablissement_id, gel_id, le);

CREATE TABLE IF NOT EXISTS cons_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie_code TEXT NOT NULL CHECK (categorie_code ~ '^[a-z]{2,8}\.[a-z_]{2,40}$'),
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    fait_generateur_le DATE NOT NULL,
    -- NULL : la règle n'a pas de durée d'utilité courante (suit un autre objet, ou non fixée).
    intermediaire_le DATE,
    sort_le DATE,
    regle_version INTEGER NOT NULL CHECK (regle_version >= 1),
    etat TEXT NOT NULL CHECK (etat IN ('actif', 'intermediaire', 'dans_lot', 'execute', 'exclu')),
    calcule_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_echeance_objet_uq UNIQUE (etablissement_id, categorie_code, objet_type, objet_id),
    CONSTRAINT cons_echeance_ordre CHECK (
        intermediaire_le IS NULL OR intermediaire_le >= fait_generateur_le),
    CONSTRAINT cons_echeance_sort_apres CHECK (
        sort_le IS NULL OR sort_le >= COALESCE(intermediaire_le, fait_generateur_le))
);
CREATE INDEX IF NOT EXISTS cons_echeance_inter_idx
    ON cons_echeance (etablissement_id, intermediaire_le) WHERE etat = 'actif' AND intermediaire_le IS NOT NULL;
CREATE INDEX IF NOT EXISTS cons_echeance_sort_idx
    ON cons_echeance (etablissement_id, sort_le) WHERE etat IN ('actif', 'intermediaire') AND sort_le IS NOT NULL;
CREATE INDEX IF NOT EXISTS cons_echeance_objet_idx ON cons_echeance (etablissement_id, objet_type, objet_id);

CREATE TABLE IF NOT EXISTS cons_intermediaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie_code TEXT NOT NULL CHECK (categorie_code ~ '^[a-z]{2,8}\.[a-z_]{2,40}$'),
    objet_type TEXT NOT NULL CHECK (objet_type ~ '^[a-z][a-z0-9_]{1,39}$'),
    objet_id UUID NOT NULL,
    depuis_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    par TEXT NOT NULL CHECK (par IN ('sys', 'personne')),
    par_compte_id UUID REFERENCES ent_user (id),
    rendu_le TIMESTAMPTZ,
    rendu_par_compte_id UUID REFERENCES ent_user (id),
    rendu_motif TEXT CHECK (rendu_motif IS NULL OR length(btrim(rendu_motif)) BETWEEN 3 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_intermediaire_par_coherent CHECK (
        (par = 'sys' AND par_compte_id IS NULL) OR (par = 'personne' AND par_compte_id IS NOT NULL)),
    CONSTRAINT cons_intermediaire_rendu_coherent CHECK (
        (rendu_le IS NULL AND rendu_par_compte_id IS NULL AND rendu_motif IS NULL)
        OR (rendu_le IS NOT NULL AND rendu_par_compte_id IS NOT NULL AND rendu_motif IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS cons_intermediaire_ouvert_uq
    ON cons_intermediaire (etablissement_id, categorie_code, objet_type, objet_id) WHERE rendu_le IS NULL;
CREATE INDEX IF NOT EXISTS cons_intermediaire_objet_idx ON cons_intermediaire (etablissement_id, objet_type, objet_id);

CREATE TABLE IF NOT EXISTS cons_execution (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN (
        'intermediaire', 'sortie', 'lot', 'effacement_droit', 'purge_traces', 'purge_ephemere', 'rejeu')),
    reference_id UUID,
    debut_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fin_le TIMESTAMPTZ,
    objets INTEGER NOT NULL DEFAULT 0 CHECK (objets >= 0),
    erreurs INTEGER NOT NULL DEFAULT 0 CHECK (erreurs >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cons_execution_fin_apres CHECK (fin_le IS NULL OR fin_le >= debut_le)
);
CREATE INDEX IF NOT EXISTS cons_execution_etab_idx ON cons_execution (etablissement_id, debut_le DESC);

-- Journal des gels : ajout seul (ni UPDATE, ni DELETE, ni TRUNCATE).
CREATE OR REPLACE FUNCTION cons_gel_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'cons_gel_journal est en ajout seul (% interdit)', TG_OP
        USING ERRCODE = '42501';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE TRIGGER cons_gel_journal_ajout_seul_trg
    BEFORE UPDATE OR DELETE ON cons_gel_journal
    FOR EACH ROW EXECUTE FUNCTION cons_gel_journal_ajout_seul();
CREATE OR REPLACE TRIGGER cons_gel_journal_sans_truncate_trg
    BEFORE TRUNCATE ON cons_gel_journal
    FOR EACH STATEMENT EXECUTE FUNCTION cons_gel_journal_ajout_seul();

-- Un gel n'est jamais supprimé : il se lève (le motif et l'auteur de la levée restent). Seule la levée, la
-- prolongation de la revue et la note changent ; l'objet, le motif et la pose sont figés.
CREATE OR REPLACE FUNCTION cons_gel_fige() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cons_gel : un gel ne se supprime pas, il se lève' USING ERRCODE = '42501';
    END IF;
    IF NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.objet_type IS DISTINCT FROM OLD.objet_type
       OR NEW.objet_id IS DISTINCT FROM OLD.objet_id
       OR NEW.motif IS DISTINCT FROM OLD.motif
       OR NEW.reference_id IS DISTINCT FROM OLD.reference_id
       OR NEW.pose_par_compte_id IS DISTINCT FROM OLD.pose_par_compte_id
       OR NEW.pose_origine IS DISTINCT FROM OLD.pose_origine
       OR NEW.pose_le IS DISTINCT FROM OLD.pose_le THEN
        RAISE EXCEPTION 'cons_gel : l''objet, le motif et la pose d''un gel sont figés' USING ERRCODE = '42501';
    END IF;
    IF OLD.leve_le IS NOT NULL AND NEW.leve_le IS DISTINCT FROM OLD.leve_le THEN
        RAISE EXCEPTION 'cons_gel : un gel levé ne se rouvre pas, on en pose un nouveau' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE TRIGGER cons_gel_fige_trg
    BEFORE UPDATE OR DELETE ON cons_gel
    FOR EACH ROW EXECUTE FUNCTION cons_gel_fige();

SELECT ent_rls_poser(ARRAY[
    'cons_gel', 'cons_gel_journal', 'cons_echeance', 'cons_intermediaire', 'cons_execution']);
