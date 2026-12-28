-- 7217 — Socle 18 : la direction choisit si une autorisation exige la signature électronique. Rejouable.

ALTER TABLE ent_acc_journal DROP CONSTRAINT IF EXISTS ent_acc_journal_acte_fo3_chk;
ALTER TABLE ent_acc_journal ADD CONSTRAINT ent_acc_journal_acte_fo3_chk CHECK (acte IN (
    'objet_active', 'objet_cree', 'objet_desactive', 'version_redigee', 'version_publiee', 'version_relue',
    'decision', 'retrait', 'lecture_detaillee', 'verification', 'reprise',
    'regle_relevee', 'desaccord_ouvert', 'desaccord_leve', 'objet_pour_source', 'document_lie', 'dossier_preuve_lu',
    'preuve_reglee'));
