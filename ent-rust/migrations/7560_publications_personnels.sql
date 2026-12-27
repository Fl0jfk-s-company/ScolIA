-- Socle 17, lot AN9 : publications adressées aux **personnels** (notes de service, informations internes). Six publics de
-- profil, sans cible, à côté de « l'établissement entier » (tout le personnel quand le public visé est `personnels`).

ALTER TABLE ent_pub_audience_critere DROP CONSTRAINT IF EXISTS ent_pub_critere_type_chk;
ALTER TABLE ent_pub_audience_critere ADD CONSTRAINT ent_pub_critere_type_chk CHECK (type IN
    ('etablissement', 'niveau', 'classe', 'groupe', 'demi_pensionnaires', 'internes', 'externes',
     'enseignants', 'vie_scolaire', 'administratifs', 'direction', 'sante', 'autres_personnels'));

ALTER TABLE ent_pub_audience_critere DROP CONSTRAINT IF EXISTS ent_pub_critere_colonne_chk;
ALTER TABLE ent_pub_audience_critere ADD CONSTRAINT ent_pub_critere_colonne_chk CHECK (
    (type IN ('etablissement', 'demi_pensionnaires', 'internes', 'externes',
              'enseignants', 'vie_scolaire', 'administratifs', 'direction', 'sante', 'autres_personnels')
        AND niveau_id IS NULL AND classe_id IS NULL AND groupe_id IS NULL)
    OR (type = 'niveau' AND niveau_id IS NOT NULL AND classe_id IS NULL AND groupe_id IS NULL)
    OR (type = 'classe' AND classe_id IS NOT NULL AND niveau_id IS NULL AND groupe_id IS NULL)
    OR (type = 'groupe' AND groupe_id IS NOT NULL AND niveau_id IS NULL AND classe_id IS NULL));

ALTER TABLE ent_pub_journal DROP CONSTRAINT IF EXISTS ent_pub_journal_acte_chk;
ALTER TABLE ent_pub_journal ADD CONSTRAINT ent_pub_journal_acte_chk CHECK (acte IN
    ('creee', 'modifiee', 'apercu', 'publiee', 'retiree', 'lue',
     'soumise', 'validee', 'renvoyee', 'programmee', 'programmation_annulee', 'reconfirmation_requise',
     'expiree', 'epinglee', 'desepinglee', 'affichage_regle', 'corrigee',
     'suivi_regle', 'relancee', 'preuve_exportee'));
