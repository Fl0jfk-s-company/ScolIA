//! Socle 46, lot DEM10 : urne électronique. **Codée mais désactivée** ([`VOTE_ELECTRONIQUE_ACTIF`]) : aucune route,
//! aucun écran. L'activer demande l'expertise indépendante de l'arrêté du 2 juillet 2024, la décision de
//! l'établissement, et de combler les manques listés ci-dessous.
//!
//! Principe : le bulletin est chiffré sur le poste de l'électeur avec la clé publique de l'élection (boîte scellée
//! X25519, `crypto_box`, RustCrypto) ; la clé privée n'est jamais conservée, elle est partagée à seuil entre les
//! membres du bureau (Shamir, `blahaj`). Aucune cryptographie maison.
//!
//! Manques avant activation (à ne pas perdre) : urne et émargement sont dans la même base (un administrateur de base
//! pourrait rapprocher les écritures), pas d'authentification forte imposée au moment du vote, pas de journal chaîné,
//! pas d'écran de vote ni de remise des secrets, pas d'expertise.

// Désactivée : hors des essais, rien n'appelle les portes internes.
#![cfg_attr(not(all(test, feature = "labo")), allow(dead_code))]

use crate::elections_ca::{exiger as exiger_etat, verrouiller};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use blahaj::{Share, Sharks};
use crypto_box::aead::OsRng;
use crypto_box::{PublicKey, SecretKey};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Interrupteur de la plateforme. Passer à `true` est une décision de Florian, après expertise (R-IVD27).
pub const VOTE_ELECTRONIQUE_ACTIF: bool = false;

/// Longueur en octets d'un secret de vote à usage unique.
const OCTETS_JETON: usize = 16;

pub struct UrneScellee {
    pub cle_publique: Vec<u8>,
    /// Une part par membre du bureau, à remettre en main propre : elles ne sont pas conservées.
    pub parts: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Depouillement {
    pub voix: Vec<(Uuid, u32)>,
    pub blancs: u32,
    pub nuls: u32,
}

fn hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

fn dehex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

fn empreinte(octets: &[u8]) -> String {
    hex(&Sha256::digest(octets))
}

/// Chiffrement du bulletin, destiné au poste de l'électeur : `liste = None` est un vote blanc.
pub fn chiffrer_bulletin(cle_publique: &[u8], liste: Option<Uuid>) -> Result<Vec<u8>, EntDbError> {
    let cle: [u8; 32] = cle_publique
        .try_into()
        .map_err(|_| refus(RefusMetier::Invalide, "clé d'urne invalide"))?;
    let clair = liste.map_or_else(|| "blanc".to_string(), |l| l.to_string());
    PublicKey::from(cle)
        .seal(&mut OsRng, clair.as_bytes())
        .map_err(|_| refus(RefusMetier::Invalide, "chiffrement impossible"))
}

fn exiger_actif(essai: bool) -> Result<(), EntDbError> {
    if VOTE_ELECTRONIQUE_ACTIF || essai {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "le vote électronique n'est pas activé",
        ))
    }
}

impl PgEnt {
    /// Scellement : clé générée, partagée, puis oubliée.
    pub async fn urne_sceller(
        &self,
        etab: Uuid,
        election_id: Uuid,
        seuil: u8,
        parts: u8,
    ) -> Result<UrneScellee, EntDbError> {
        self.urne_sceller_avec(etab, election_id, seuil, parts, false)
            .await
    }

    pub(crate) async fn urne_sceller_avec(
        &self,
        etab: Uuid,
        election_id: Uuid,
        seuil: u8,
        parts: u8,
        essai: bool,
    ) -> Result<UrneScellee, EntDbError> {
        exiger_actif(essai)?;
        if seuil < 2 || parts < seuil || parts > 15 {
            return Err(refus(
                RefusMetier::Invalide,
                "seuil d'au moins 2, parts entre le seuil et 15",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, election_id).await?;
        exiger_etat(
            &e,
            &["liste_figee", "candidatures_arretees"],
            "l'urne se scelle avant l'ouverture du vote",
        )?;
        let secrete = SecretKey::generate(&mut OsRng);
        let publique = secrete.public_key().as_bytes().to_vec();
        let parts_secretes: Vec<Vec<u8>> = Sharks(seuil)
            .dealer(&secrete.to_bytes())
            .take(usize::from(parts))
            .map(|p| Vec::from(&p))
            .collect();
        let empreintes: Vec<String> = parts_secretes.iter().map(|p| empreinte(p)).collect();
        let r = sqlx::query(
            "INSERT INTO ent_urne (election_id, etablissement_id, cle_publique, seuil, parts, empreintes_parts)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (election_id) DO NOTHING",
        )
        .bind(election_id)
        .bind(etab)
        .bind(hex(&publique))
        .bind(i16::from(seuil))
        .bind(i16::from(parts))
        .bind(&empreintes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "l'urne de cette élection est déjà scellée",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(UrneScellee {
            cle_publique: publique,
            parts: parts_secretes.iter().map(|p| hex(p)).collect(),
        })
    }

    /// Secrets à usage unique, un par électeur inscrit sans secret : rendus une seule fois, pour être remis par un
    /// autre canal que la session ScolIA.
    pub(crate) async fn urne_jetons_avec(
        &self,
        etab: Uuid,
        election_id: Uuid,
        essai: bool,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        exiger_actif(essai)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let electeurs: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT el.id FROM ent_election_electeur el
              WHERE el.etablissement_id = $1 AND el.election_id = $2 AND el.retire_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_urne_jeton j WHERE j.etablissement_id = $1 AND j.election_id = $2 AND j.electeur_id = el.id)",
        )
        .bind(etab)
        .bind(election_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut rendus = Vec::with_capacity(electeurs.len());
        for (electeur,) in electeurs {
            let mut octets = [0u8; OCTETS_JETON];
            crypto_box::aead::rand_core::RngCore::fill_bytes(&mut OsRng, &mut octets);
            let secret = hex(&octets);
            sqlx::query("INSERT INTO ent_urne_jeton (id, etablissement_id, election_id, electeur_id, empreinte) VALUES ($1,$2,$3,$4,$5)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(election_id)
                .bind(electeur)
                .bind(empreinte(secret.as_bytes()))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            rendus.push((electeur, secret));
        }
        tx.commit().await.map_err(db)?;
        Ok(rendus)
    }

    /// Dépôt d'un bulletin déjà chiffré. Le secret est détruit à l'émargement ; rend le récépissé (empreinte).
    pub(crate) async fn urne_voter_avec(
        &self,
        etab: Uuid,
        election_id: Uuid,
        electeur_id: Uuid,
        secret: &str,
        chiffre: &[u8],
        par: Uuid,
        essai: bool,
    ) -> Result<String, EntDbError> {
        exiger_actif(essai)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, election_id).await?;
        exiger_etat(&e, &["candidatures_arretees"], "le vote n'est pas ouvert")?;
        let (ouverte,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_urne WHERE etablissement_id = $1 AND election_id = $2 AND etat = 'scellee')")
            .bind(etab)
            .bind(election_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !ouverte {
            return Err(refus(RefusMetier::Conflit, "urne absente ou close"));
        }
        let consomme = sqlx::query("DELETE FROM ent_urne_jeton WHERE etablissement_id = $1 AND election_id = $2 AND electeur_id = $3 AND empreinte = $4")
            .bind(etab)
            .bind(election_id)
            .bind(electeur_id)
            .bind(empreinte(secret.as_bytes()))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if consomme.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Invalide,
                "secret de vote invalide ou déjà utilisé",
            ));
        }
        sqlx::query("INSERT INTO ent_election_emargement (id, etablissement_id, election_id, electeur_id, modalite, saisi_par) VALUES ($1,$2,$3,$4,'electronique',$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(election_id)
            .bind(electeur_id)
            .bind(par)
            .execute(&mut *tx)
            .await
            .map_err(|err| match &err {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus(RefusMetier::Conflit, "cet électeur a déjà émargé"),
                _ => db(err),
            })?;
        let recu = empreinte(chiffre);
        sqlx::query("INSERT INTO ent_urne_bulletin (id, etablissement_id, election_id, chiffre, empreinte) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(election_id)
            .bind(hex(chiffre))
            .bind(&recu)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(recu)
    }

    /// Clôture : empreinte de l'urne (bulletins triés) figée avant tout dépouillement ; les secrets restants sont détruits.
    pub(crate) async fn urne_clore_avec(
        &self,
        etab: Uuid,
        election_id: Uuid,
        essai: bool,
    ) -> Result<String, EntDbError> {
        exiger_actif(essai)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, etab, election_id).await?;
        let empreintes: Vec<(String,)> = sqlx::query_as("SELECT empreinte FROM ent_urne_bulletin WHERE etablissement_id = $1 AND election_id = $2 ORDER BY empreinte")
            .bind(etab)
            .bind(election_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let sceau = empreinte(
            empreintes
                .iter()
                .map(|e| e.0.as_str())
                .collect::<Vec<_>>()
                .join("\n")
                .as_bytes(),
        );
        let r = sqlx::query("UPDATE ent_urne SET etat = 'close', empreinte_close = $3 WHERE etablissement_id = $1 AND election_id = $2 AND etat = 'scellee'")
            .bind(etab)
            .bind(election_id)
            .bind(&sceau)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus(RefusMetier::Conflit, "urne absente ou déjà close"));
        }
        sqlx::query("DELETE FROM ent_urne_jeton WHERE etablissement_id = $1 AND election_id = $2")
            .bind(etab)
            .bind(election_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(sceau)
    }

    /// Dépouillement, urne close et parts réunies au seuil.
    pub(crate) async fn urne_depouiller_avec(
        &self,
        etab: Uuid,
        election_id: Uuid,
        parts: &[String],
        essai: bool,
    ) -> Result<Depouillement, EntDbError> {
        exiger_actif(essai)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let u: Option<(String, i16, Vec<String>, String)> = sqlx::query_as(
            "SELECT cle_publique, seuil, empreintes_parts, etat FROM ent_urne WHERE etablissement_id = $1 AND election_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(election_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (publique, seuil, empreintes, etat) = u.ok_or_else(introuvable)?;
        if etat != "close" {
            return Err(refus(RefusMetier::Conflit, "l'urne doit être close"));
        }
        let mut reconnues: Vec<Vec<u8>> = parts
            .iter()
            .filter_map(|p| dehex(p.trim()))
            .filter(|p| empreintes.contains(&empreinte(p)))
            .collect();
        reconnues.sort();
        reconnues.dedup();
        if reconnues.len() < seuil as usize {
            return Err(refus(
                RefusMetier::Invalide,
                "pas assez de parts reconnues pour ouvrir l'urne",
            ));
        }
        let lues: Vec<Share> = reconnues
            .iter()
            .filter_map(|p| Share::try_from(p.as_slice()).ok())
            .collect();
        let cle: [u8; 32] = Sharks(seuil as u8)
            .recover(&lues)
            .ok()
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| {
                refus(
                    RefusMetier::Invalide,
                    "les parts ne reconstituent pas la clé",
                )
            })?;
        let secrete = SecretKey::from(cle);
        if hex(secrete.public_key().as_bytes()) != publique {
            return Err(refus(
                RefusMetier::Invalide,
                "les parts ne reconstituent pas la clé",
            ));
        }
        let listes: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_election_liste WHERE etablissement_id = $1 AND election_id = $2 ORDER BY id")
            .bind(etab)
            .bind(election_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let bulletins: Vec<(String,)> = sqlx::query_as("SELECT chiffre FROM ent_urne_bulletin WHERE etablissement_id = $1 AND election_id = $2 ORDER BY empreinte")
            .bind(etab)
            .bind(election_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut resultat = Depouillement {
            voix: listes.iter().map(|l| (l.0, 0)).collect(),
            blancs: 0,
            nuls: 0,
        };
        for (chiffre,) in bulletins {
            let clair = dehex(&chiffre)
                .and_then(|c| secrete.unseal(&c).ok())
                .and_then(|c| String::from_utf8(c).ok());
            match clair.as_deref() {
                Some("blanc") => resultat.blancs += 1,
                Some(texte) => match Uuid::parse_str(texte)
                    .ok()
                    .and_then(|id| resultat.voix.iter_mut().find(|v| v.0 == id))
                {
                    Some(v) => v.1 += 1,
                    None => resultat.nuls += 1,
                },
                None => resultat.nuls += 1,
            }
        }
        sqlx::query("UPDATE ent_urne SET etat = 'depouillee' WHERE etablissement_id = $1 AND election_id = $2")
            .bind(etab)
            .bind(election_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(resultat)
    }
}
