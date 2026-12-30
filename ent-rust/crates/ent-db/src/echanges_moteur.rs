//! Socle 9, lots X1, X2a et X2c : le moteur d'échanges branché sur l'import des élèves.
//!
//! * X1 : chaque fichier déposé a sa réception (empreinte, canal, analyse) et son lot avec ses étapes
//!   (`ent_ech_reception`, `ent_ech_lot`, `ent_ech_lot_etape`) ; un fichier déjà reçu est signalé.
//! * X2a : « c'est le même élève » / « ce n'est pas lui » se mémorise (`ent_ech_correspondance`, clé en empreinte,
//!   jamais le nom en clair) et se défait.
//! * X2c : un fichier qui changerait l'état civil d'une part anormale des élèves, ou d'où ils disparaissent, est bloqué
//!   à l'application ; la direction lève le blocage avec un motif (passkey récente exigée par la route).

use chrono::{DateTime, Utc};
use ent_auth::Role;
use ent_echanges::empreinte_sha256;
use ent_types::echanges_ecrans::{CorrespondanceDto, RapprochementLigneDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::imports::{donnees_map, valider_ligne, LigneValide};
use crate::internat_nuit::refus;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Code du connecteur et famille des correspondances du tableur des élèves.
const CONNECTEUR: &str = "tableur.eleves";
const FAMILLE: &str = "scolia_eleves";

/// Empreinte HMAC qui désigne une ligne sans INE : nom, prénom et date de naissance normalisés, jamais en clair.
pub(crate) fn cle_source(l: &LigneValide) -> Result<String, EntDbError> {
    let n = |v: &str| ent_echanges::normaliser(ent_echanges::Normalisation::Nom, v);
    let brut = format!(
        "{}|{}|{}",
        n(&l.nom),
        n(&l.prenom),
        l.date_naissance.map(|d| d.to_string()).unwrap_or_default()
    );
    ent_auth::SecretBox::from_env()?
        .hmac_hex("ent_ech_correspondance", brut.as_bytes())
        .map_err(|_| refus("secret serveur indisponible"))
}

/// Ce que la mémoire sait de cette ligne : l'élève confirmé, et ceux déclarés « pas lui ».
pub(crate) async fn memoire_ligne_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneValide,
) -> Result<(Option<Uuid>, Vec<Uuid>), EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT c.entite_id, c.nature FROM ent_ech_correspondance c JOIN ent_eleve e \
              ON e.id = c.entite_id AND e.etablissement_id = c.etablissement_id \
          WHERE c.etablissement_id = $1 AND c.famille = $2 AND c.type_entite = 'eleve' AND c.cle_source = $3 \
            AND e.fusionne_dans IS NULL",
    )
    .bind(etab)
    .bind(FAMILLE)
    .bind(cle_source(l)?)
    .fetch_all(conn)
    .await?;
    Ok((
        l.iter().find(|c| c.1 == "meme").map(|c| c.0),
        l.into_iter()
            .filter(|c| c.1 == "distinct")
            .map(|c| c.0)
            .collect(),
    ))
}

/// X1 : réception et lot du moteur, sous le même identifiant que le lot d'import.
pub(crate) async fn recevoir_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    lot_id: Uuid,
    nom: &str,
    contenu: &[u8],
    nb_lignes: i32,
    nb_rejets: i32,
) -> Result<(), EntDbError> {
    let reception = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_ech_reception (id, etablissement_id, empreinte_sha256, taille, nom_fichier, canal, \
             recu_par_user_id, analyse_statut) VALUES ($1,$2,$3,$4,left($5, 255),'depot',$6,'saine')",
    )
    .bind(reception)
    .bind(etab)
    .bind(empreinte_sha256(contenu))
    .bind(i64::try_from(contenu.len()).unwrap_or(i64::MAX))
    .bind(nom)
    .bind(actor)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO ent_ech_lot (id, etablissement_id, reception_id, connecteur, version_format, sens, statut, \
             nb_enregistrements, nb_rejets) VALUES ($1,$2,$3,$4,'v1','entrant','previsualise',$5,$6)",
    )
    .bind(lot_id)
    .bind(etab)
    .bind(reception)
    .bind(CONNECTEUR)
    .bind(nb_lignes)
    .bind(nb_rejets)
    .execute(&mut *conn)
    .await?;
    for etape in ["reception", "lecture", "rapprochement"] {
        etape_tx(conn, etab, lot_id, etape).await?;
    }
    Ok(())
}

async fn etape_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    lot_id: Uuid,
    etape: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_ech_lot_etape (id, etablissement_id, lot_id, etape, fin, resultat) \
         SELECT $1, $2, $3, $4, now(), 'ok' WHERE EXISTS (SELECT 1 FROM ent_ech_lot WHERE etablissement_id = $2 AND id = $3)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(lot_id)
    .bind(etape)
    .execute(conn)
    .await?;
    Ok(())
}

/// Le lot change d'état (`applique`, `abandonne`, `annule`). Les lots antérieurs au moteur n'ont pas de ligne ici.
pub(crate) async fn clore_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    lot_id: Uuid,
    statut: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_ech_lot SET statut = $3, \
             applique_par_user_id = CASE WHEN $3 = 'applique' THEN $4 ELSE applique_par_user_id END, \
             applique_le = CASE WHEN $3 = 'applique' THEN now() ELSE applique_le END, \
             annule_par_user_id = CASE WHEN $3 = 'annule' THEN $4 ELSE annule_par_user_id END, \
             annule_le = CASE WHEN $3 = 'annule' THEN now() ELSE annule_le END \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(lot_id)
    .bind(statut)
    .bind(actor)
    .execute(&mut *conn)
    .await?;
    etape_tx(
        conn,
        etab,
        lot_id,
        if statut == "applique" {
            "application"
        } else {
            "annulation"
        },
    )
    .await
}

/// La date du premier dépôt du même fichier, s'il a déjà été reçu avant ce lot.
pub(crate) async fn deja_recu_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    lot_id: Uuid,
) -> Result<Option<DateTime<Utc>>, EntDbError> {
    Ok(sqlx::query_scalar(
        "SELECT min(avant.recu_le) FROM ent_ech_lot l \
           JOIN ent_ech_reception r ON r.id = l.reception_id AND r.etablissement_id = l.etablissement_id \
           JOIN ent_ech_reception avant ON avant.etablissement_id = r.etablissement_id \
                AND avant.empreinte_sha256 = r.empreinte_sha256 AND avant.recu_le < r.recu_le \
          WHERE l.etablissement_id = $1 AND l.id = $2",
    )
    .bind(etab)
    .bind(lot_id)
    .fetch_one(conn)
    .await?)
}

/// X2c : refuse d'appliquer un lot au volume anormal qui n'a pas été débloqué.
pub(crate) async fn garde_fou_volume_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    lot_id: Uuid,
    fichier_complet: bool,
) -> Result<(), EntDbError> {
    let leve: Option<bool> = sqlx::query_scalar(
        "SELECT garde_fou_leve_par_user_id IS NOT NULL FROM ent_ech_lot WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(lot_id)
    .fetch_optional(&mut *conn)
    .await?;
    if leve == Some(true) {
        return Ok(());
    }
    let actifs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND status = 'actif' AND fusionne_dans IS NULL",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await?;
    // Les seuils sont réglables par l'établissement, dans les bornes du registre (ITP-41).
    let effectif_min = crate::structure_etab::structure::entier(
        conn,
        etab,
        crate::echanges_suivi::REGLAGE_EFFECTIF_MIN,
    )
    .await?;
    let seuil = crate::structure_etab::structure::entier(
        conn,
        etab,
        crate::echanges_suivi::REGLAGE_SEUIL_PCT,
    )
    .await?;
    if actifs < effectif_min {
        return Ok(());
    }
    let mut touches = crate::echanges_memoire::eleves_differents_tx(conn, etab, lot_id).await?;
    // Un fichier complet (SIECLE) dont des élèves présents disparaissent.
    if fichier_complet {
        touches += sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_import_ligne l WHERE l.etablissement_id = $1 AND l.lot_id = $2 AND l.eleve_id = e.id)",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_one(&mut *conn)
        .await?;
    }
    if touches * 100 > actifs * seuil {
        return Err(EntDbError::Refus(
            RefusMetier::Conflit,
            "Garde-fou : ce fichier changerait l'état civil, ou ferait disparaître, une part d'élèves supérieure au seuil réglé (20 % par défaut). Vérifiez \
             qu'il s'agit bien de votre établissement et de la bonne année. La direction peut lever ce blocage avec un motif.",
        ));
    }
    Ok(())
}

impl PgEnt {
    /// ITP-10 : la direction lève le garde-fou de volume d'un lot en attente, avec un motif (journalisé).
    pub async fn imports_lever_garde_fou_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif.trim();
        if !(5..=500).contains(&motif.chars().count()) {
            return Err(refus("indiquez un motif de 5 à 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_ech_lot SET garde_fou_leve_par_user_id = $3, garde_fou_motif = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'previsualise'",
        )
        .bind(etab)
        .bind(lot_id)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(crate::vie_scolaire::introuvable());
        }
        tx.commit().await?;
        self.audit_acces(
            etab,
            Some(actor),
            "",
            role,
            "import_garde_fou",
            &format!("Garde-fou d'import levé : {motif}"),
        )
        .await;
        Ok(())
    }

    /// ITP-13 : les lignes d'un lot rapprochées d'un élève par son identité seule (sans INE), à confirmer.
    pub async fn imports_rapprochements_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<Vec<RapprochementLigneDto>, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<(Uuid, i32, serde_json::Value, Uuid, String)> = sqlx::query_as(
            "SELECT l.id, l.numero, ent_import_ligne_donnees(l), e.id, e.nom || ' ' || e.prenom FROM ent_import_ligne l \
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id \
              WHERE l.etablissement_id = $1 AND l.lot_id = $2 AND l.statut = 'existant' \
                AND NOT ent_eleve_confidentiel($1, e.id) ORDER BY l.numero",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await?;
        let mut sortie = Vec::new();
        for (ligne_id, numero, donnees, eleve_id, eleve) in lignes {
            let (l, _) = valider_ligne(&donnees_map(&donnees));
            // L'INE est une preuve, et une confirmation déjà donnée ne se redemande pas.
            if l.ine.is_some() || memoire_ligne_tx(&mut tx, etab, &l).await?.0 == Some(eleve_id) {
                continue;
            }
            sortie.push(RapprochementLigneDto {
                ligne_id,
                numero,
                ligne: format!("{} {}", l.nom, l.prenom),
                eleve_id,
                eleve,
            });
        }
        Ok(sortie)
    }

    /// ITP-13, ITP-14 : mémorise « même élève » ou « pas lui ». « Pas lui » reclasse la ligne à créer.
    pub async fn imports_rapprocher_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne_id: Uuid,
        meme: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r: Option<(Uuid, serde_json::Value, Uuid)> = sqlx::query_as(
            "SELECT l.lot_id, ent_import_ligne_donnees(l), l.eleve_id FROM ent_import_ligne l \
               JOIN ent_import_lot t ON t.id = l.lot_id AND t.etablissement_id = l.etablissement_id \
              WHERE l.etablissement_id = $1 AND l.id = $2 AND l.statut = 'existant' AND l.eleve_id IS NOT NULL \
                AND t.statut = 'previsualise' AND NOT ent_eleve_confidentiel($1, l.eleve_id) FOR UPDATE OF l",
        )
        .bind(etab)
        .bind(ligne_id)
        .fetch_optional(&mut *tx)
        .await?;
        let (lot_id, donnees, eleve) = r.ok_or_else(crate::vie_scolaire::introuvable)?;
        let (l, _) = valider_ligne(&donnees_map(&donnees));
        let cle = cle_source(&l)?;
        // Une seule réponse « même » par clé : la nouvelle remplace l'ancienne.
        sqlx::query(
            "DELETE FROM ent_ech_correspondance WHERE etablissement_id = $1 AND famille = $2 AND type_entite = 'eleve' \
                AND cle_source = $3 AND (nature = 'meme' OR entite_id = $4)",
        )
        .bind(etab)
        .bind(FAMILLE)
        .bind(&cle)
        .bind(eleve)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO ent_ech_correspondance (id, etablissement_id, famille, type_entite, cle_source, entite_id, nature, \
                 confirme_par_user_id, origine_lot_id) \
             SELECT $1,$2,$3,'eleve',$4,$5,$6,$7, (SELECT id FROM ent_ech_lot WHERE etablissement_id = $2 AND id = $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(FAMILLE)
        .bind(&cle)
        .bind(eleve)
        .bind(if meme { "meme" } else { "distinct" })
        .bind(actor)
        .bind(lot_id)
        .execute(&mut *tx)
        .await?;
        if !meme {
            sqlx::query(
                "UPDATE ent_import_ligne SET statut = 'a_creer', eleve_id = NULL, classe_avant_id = NULL, classe_cible_id = NULL, \
                     classe_origine = NULL, classe_decision = NULL, traite_par = $3, traite_le = now() \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(ligne_id)
            .bind(actor)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// ITP-17 : les correspondances mémorisées.
    pub async fn imports_correspondances_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CorrespondanceDto>, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT c.id, e.id, e.nom || ' ' || e.prenom, c.nature, c.confirme_le FROM ent_ech_correspondance c \
               JOIN ent_eleve e ON e.id = c.entite_id AND e.etablissement_id = c.etablissement_id \
              WHERE c.etablissement_id = $1 AND c.type_entite = 'eleve' AND NOT ent_eleve_confidentiel($1, e.id) \
              ORDER BY c.confirme_le DESC LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(|(id, eleve_id, eleve, nature, le)| CorrespondanceDto {
                id,
                eleve_id,
                eleve,
                meme: nature == "meme",
                le,
            })
            .collect())
    }

    /// ITP-15 : défaire une correspondance ; la question sera reposée au prochain fichier.
    pub async fn imports_oublier_correspondance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "DELETE FROM ent_ech_correspondance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(crate::vie_scolaire::introuvable());
        }
        tx.commit().await?;
        Ok(())
    }
}
