-- Socle 28, lots MS9 et MS10 : incidents, maintenances, exercices de restauration, suivi personnel de l'aide. Additif et rejouable.
-- Tables de plateforme (`plt_`) : écrites par la console de l'opérateur seule ; aucun nom ni donnée d'établissement dans les textes.

CREATE TABLE IF NOT EXISTS plt_incident (
    id UUID PRIMARY KEY,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 5 AND 160),
    composant TEXT NOT NULL CHECK (composant IN ('web', 'mobile', 'avis_absence', 'courriels', 'sms', 'documents', 'sauvegardes')),
    gravite TEXT NOT NULL CHECK (gravite IN ('panne', 'degrade', 'information')),
    -- Vrai : tous les établissements ; faux : ceux de `plt_incident_etab`.
    pour_tous BOOLEAN NOT NULL DEFAULT true,
    debut_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fin_le TIMESTAMPTZ,
    -- Ce qu'il s'est passé et ce qui change, écrit à la clôture.
    compte_rendu TEXT CHECK (compte_rendu IS NULL OR char_length(btrim(compte_rendu)) BETWEEN 10 AND 4000),
    -- Vrai : des données ont pu être touchées ; l'établissement ouvre alors une violation dans son registre.
    donnees_touchees BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT plt_incident_fin_chk CHECK ((fin_le IS NULL) = (compte_rendu IS NULL) AND (fin_le IS NULL OR fin_le >= debut_le))
);
CREATE INDEX IF NOT EXISTS plt_incident_debut_idx ON plt_incident (debut_le DESC);

CREATE TABLE IF NOT EXISTS plt_incident_point (
    id UUID PRIMARY KEY,
    incident_id UUID NOT NULL REFERENCES plt_incident (id) ON DELETE CASCADE,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 5 AND 1000),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS plt_incident_point_idx ON plt_incident_point (incident_id, le);

CREATE TABLE IF NOT EXISTS plt_incident_etab (
    incident_id UUID NOT NULL REFERENCES plt_incident (id) ON DELETE CASCADE,
    etablissement_id UUID NOT NULL REFERENCES ent_etablissement (id),
    PRIMARY KEY (incident_id, etablissement_id)
);
CREATE INDEX IF NOT EXISTS plt_incident_etab_idx ON plt_incident_etab (etablissement_id);

CREATE TABLE IF NOT EXISTS plt_maintenance (
    id UUID PRIMARY KEY,
    description TEXT NOT NULL CHECK (char_length(btrim(description)) BETWEEN 5 AND 500),
    debut_le TIMESTAMPTZ NOT NULL,
    fin_le TIMESTAMPTZ NOT NULL,
    annoncee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_le TIMESTAMPTZ,
    CONSTRAINT plt_maintenance_dates_chk CHECK (fin_le > debut_le AND fin_le <= debut_le + interval '24 hours')
);
CREATE INDEX IF NOT EXISTS plt_maintenance_debut_idx ON plt_maintenance (debut_le);

-- Exercices de restauration (PRA) : le dernier réussi vaut preuve pour la porte des données réelles.
CREATE TABLE IF NOT EXISTS plt_exercice_pra (
    id UUID PRIMARY KEY,
    fait_le DATE NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('restauration', 'bascule', 'papier')),
    reussi BOOLEAN NOT NULL,
    duree_minutes INTEGER NOT NULL CHECK (duree_minutes BETWEEN 1 AND 10080),
    constat TEXT NOT NULL CHECK (char_length(btrim(constat)) BETWEEN 10 AND 2000),
    operateur_id UUID NOT NULL REFERENCES plt_operateur (user_id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS plt_exercice_pra_idx ON plt_exercice_pra (fait_le DESC);

-- Alertes de service par courriel : les référents et la direction qui les ont demandées.
CREATE TABLE IF NOT EXISTS mes_alerte_service (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id)
);

-- Fiches lues et parcours faits : personnel (R-MSE18). La direction ne voit qu'un taux par profil, jamais un nom.
CREATE TABLE IF NOT EXISTS mes_aide_suivi (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_.-]{1,59}$'),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id, code)
);

SELECT ent_rls_poser(ARRAY['mes_alerte_service', 'mes_aide_suivi']);
