-- 2293 — Socle 12, lot AS10 : journal des opérations d'appel faites hors ligne (R-AS9, R-AS10, R-AS11).
-- Réf. : 12_ASSIDUITE.md §9.4, §22.2. Additive et rejouable ; RLS posée ; aucune colonne JSON.
-- Une opération (`operation_id`, UUID généré sur l'appareil) n'est appliquée qu'une fois : la clé primaire fait l'idempotence
-- (un lot reçu deux fois rend les mêmes résultats). Le résultat est `appliquee`, `compatible` (rien à écrire : la ligne est déjà
-- dans cet état, ou un constat d'adulte gagne sur un « absent »), `conflit` (à trancher par la vie scolaire) ou `refusee`.
-- Ajout seul, sauf la décision de la vie scolaire sur un conflit (une seule fois). Conservée trois mois (purge à venir).

CREATE TABLE IF NOT EXISTS public.ent_appel_operation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    operation_id UUID NOT NULL,
    appel_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    auteur_id UUID NOT NULL,
    etat TEXT NOT NULL CHECK (etat IN ('present', 'absent', 'retard', 'localise', 'present_dispense')),
    minutes INTEGER CHECK (minutes IS NULL OR minutes BETWEEN 1 AND 600),
    lieu_code TEXT CHECK (lieu_code IS NULL OR char_length(lieu_code) BETWEEN 1 AND 40),
    saisie_appareil_le TIMESTAMPTZ NOT NULL,
    version_base INTEGER CHECK (version_base IS NULL OR version_base >= 0),
    recue_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    resultat TEXT NOT NULL CHECK (resultat IN ('appliquee', 'compatible', 'conflit', 'refusee')),
    raison_code TEXT CHECK (raison_code IS NULL OR raison_code IN
        ('deja_a_jour', 'constat_adulte_gagne', 'ligne_modifiee', 'appel_deja_valide', 'trop_ancienne', 'ligne_inconnue', 'saisie_invalide')),
    tranche_par UUID,
    tranche_le TIMESTAMPTZ,
    tranche_decision TEXT CHECK (tranche_decision IS NULL OR tranche_decision IN ('appliquer', 'ecarter')),
    PRIMARY KEY (etablissement_id, operation_id),
    CONSTRAINT ent_appel_operation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_appel_operation_tranche_ck CHECK (
        (tranche_decision IS NULL) = (tranche_le IS NULL AND tranche_par IS NULL) AND (tranche_decision IS NULL OR resultat = 'conflit'))
);
CREATE INDEX IF NOT EXISTS ent_appel_operation_conflits_idx ON public.ent_appel_operation (etablissement_id, recue_le) WHERE resultat = 'conflit' AND tranche_decision IS NULL;
CREATE INDEX IF NOT EXISTS ent_appel_operation_appel_idx ON public.ent_appel_operation (etablissement_id, appel_id);

SELECT ent_rls_poser(ARRAY['ent_appel_operation']);
