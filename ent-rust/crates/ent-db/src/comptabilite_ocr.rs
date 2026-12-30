//! Socle 48, lot CG21 : lecture des **scans** (images et PDF sans texte) par le programme isolé `ent-ocr` (`ent-rust/ocr/`).
//!
//! Le serveur ne charge aucun moteur : il écrit le fichier (déjà passé à l'antivirus) dans un fichier temporaire privé, lance la
//! commande `ENT_OCR_COMMANDE` avec un environnement vidé (seuls les chemins du moteur passent), borne le temps et la sortie, puis
//! efface le fichier. Sans commande configurée, rien ne change : le scan se saisit à la main. Aucune donnée ne quitte le serveur.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::sync::Semaphore;
use uuid::Uuid;

/// Moteur enregistré avec chaque champ lu sur un scan.
pub const MOTEUR_SCAN: &str = "ocr-ppocrv6+regles-1";

const DELAI: Duration = Duration::from_secs(90);
const SORTIE_MAX: u64 = 2 * 1024 * 1024;
/// Deux lectures à la fois : le moteur occupe plusieurs cœurs et quelques centaines de Mo.
const SIMULTANEES: usize = 2;
/// Seules variables transmises au lecteur (ni base, ni secrets).
const VARIABLES: [&str; 3] = ["ENT_OCR_MODELES", "ORT_DYLIB_PATH", "LD_LIBRARY_PATH"];

#[derive(Clone)]
pub struct LecteurScans {
    commande: PathBuf,
    places: Arc<Semaphore>,
}

impl LecteurScans {
    pub fn new(commande: impl Into<PathBuf>) -> Self {
        Self {
            commande: commande.into(),
            places: Arc::new(Semaphore::new(SIMULTANEES)),
        }
    }

    /// `None` si `ENT_OCR_COMMANDE` n'est pas défini.
    pub fn depuis_env() -> Option<Self> {
        std::env::var_os("ENT_OCR_COMMANDE")
            .filter(|v| !v.is_empty())
            .map(Self::new)
    }

    /// Texte de chaque page. L'erreur est un message court, sans contenu de la pièce.
    pub async fn lire(&self, octets: &[u8], extension: &str) -> Result<Vec<String>, String> {
        let _place = tokio::time::timeout(DELAI, self.places.acquire())
            .await
            .map_err(|_| "lecteur occupé".to_string())?
            .map_err(|_| "lecteur arrêté".to_string())?;
        // Effacé dans tous les cas, y compris si la demande est abandonnée en route (navigateur fermé) ou si l'écriture échoue.
        let fichier = Temporaire(
            std::env::temp_dir().join(format!("ent-ocr-{}.{extension}", Uuid::new_v4())),
        );
        ecrire_prive(&fichier.0, octets)
            .await
            .map_err(|_| "fichier temporaire impossible".to_string())?;
        self.lancer(&fichier.0).await.map(|s| assembler(&s))
    }

    async fn lancer(&self, chemin: &Path) -> Result<String, String> {
        let mut commande = tokio::process::Command::new(&self.commande);
        commande
            .arg(chemin)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        for v in VARIABLES {
            if let Some(valeur) = std::env::var_os(v) {
                commande.env(v, valeur);
            }
        }
        let mut enfant = commande
            .spawn()
            .map_err(|_| "lecteur de scans introuvable".to_string())?;
        let sortie = enfant
            .stdout
            .take()
            .ok_or_else(|| "lecteur sans sortie".to_string())?;
        let travail = async {
            let mut octets = Vec::new();
            sortie
                .take(SORTIE_MAX)
                .read_to_end(&mut octets)
                .await
                .map_err(|_| "sortie illisible".to_string())?;
            // Sortie pleine : on n'attend pas un lecteur bloqué sur un tube que personne ne vide.
            if octets.len() as u64 >= SORTIE_MAX {
                return Err("sortie du lecteur trop grande".to_string());
            }
            let fin = enfant
                .wait()
                .await
                .map_err(|_| "lecteur interrompu".to_string())?;
            if !fin.success() {
                return Err("le lecteur a échoué".to_string());
            }
            Ok(String::from_utf8_lossy(&octets).into_owned())
        };
        tokio::time::timeout(DELAI, travail)
            .await
            .map_err(|_| "lecture trop longue".to_string())?
    }
}

/// Fichier temporaire effacé dès qu'il n'est plus tenu.
struct Temporaire(PathBuf);

impl Drop for Temporaire {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

async fn ecrire_prive(chemin: &Path, octets: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut f = options.open(chemin).await?;
    f.write_all(octets).await?;
    f.flush().await
}

struct Boite {
    y: f32,
    x: f32,
    haut: f32,
    texte: String,
}

/// Reconstitue les lignes de chaque page à partir des boîtes (`page x y hauteur pente texte`) : l'inclinaison de la page (pente
/// médiane) est retirée, puis les boîtes à même hauteur forment une ligne, de gauche à droite.
pub fn assembler(sortie: &str) -> Vec<String> {
    let mut pages: std::collections::BTreeMap<u32, Vec<(f32, f32, f32, f32, String)>> =
        Default::default();
    for ligne in sortie.lines() {
        let mut c = ligne.splitn(6, '\t');
        let (Some(p), Some(x), Some(y), Some(h), Some(pente), Some(texte)) =
            (c.next(), c.next(), c.next(), c.next(), c.next(), c.next())
        else {
            continue;
        };
        let (Ok(p), Ok(x), Ok(y), Ok(h), Ok(pente)) = (
            p.parse::<u32>(),
            x.parse::<f32>(),
            y.parse::<f32>(),
            h.parse::<f32>(),
            pente.parse::<f32>(),
        ) else {
            continue;
        };
        if !(1..=500).contains(&p)
            || !x.is_finite()
            || !y.is_finite()
            || !h.is_finite()
            || texte.trim().is_empty()
        {
            continue;
        }
        pages
            .entry(p)
            .or_default()
            .push((x, y, h, pente, texte.trim().to_string()));
    }
    let derniere = pages.keys().next_back().copied().unwrap_or(0);
    (1..=derniere)
        .map(|p| {
            let zones = pages.get(&p).map(Vec::as_slice).unwrap_or_default();
            let mut pentes: Vec<f32> = zones
                .iter()
                .map(|z| z.3)
                .filter(|v| v.is_finite())
                .collect();
            pentes.sort_by(f32::total_cmp);
            let pente = pentes.get(pentes.len() / 2).copied().unwrap_or(0.0);
            let mut boites: Vec<Boite> = zones
                .iter()
                .map(|(x, y, h, _, t)| Boite {
                    y: y - pente * x,
                    x: *x,
                    haut: *h,
                    texte: t.clone(),
                })
                .collect();
            boites.sort_by(|a, b| a.y.total_cmp(&b.y));
            let mut lignes: Vec<(f32, Vec<Boite>)> = Vec::new();
            for b in boites {
                match lignes.last_mut() {
                    Some(l) if (b.y - l.0).abs() < b.haut * 0.6 => l.1.push(b),
                    _ => lignes.push((b.y, vec![b])),
                }
            }
            let texte = lignes
                .into_iter()
                .map(|(_, mut l)| {
                    l.sort_by(|a, b| a.x.total_cmp(&b.x));
                    l.into_iter()
                        .map(|b| b.texte)
                        .collect::<Vec<_>>()
                        .join("  ")
                })
                .collect::<Vec<_>>()
                .join("\n");
            texte.chars().take(60_000).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_lignes_se_reconstituent_malgre_l_inclinaison() {
        // Page penchée de 0,1 : « Total TTC » et son montant sont décalés de 40 points verticalement pour 400 horizontaux.
        let sortie = "1\t500\t150\t20\t0.1\t108,52 €\n1\t100\t110\t20\t0.1\tTotal TTC\n1\t100\t70\t20\t0.1\tTotal HT\n2\t10\t10\t20\tNaN\tAnnexe\nbruit\n";
        assert_eq!(
            assembler(sortie),
            vec![
                "Total HT\nTotal TTC  108,52 €".to_string(),
                "Annexe".to_string()
            ]
        );
        assert!(assembler("").is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn le_lecteur_est_lance_borne_et_son_echec_est_dit() {
        use std::os::unix::fs::PermissionsExt;
        let dossier = std::env::temp_dir().join(format!("ent-ocr-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dossier).unwrap();
        let script = |nom: &str, corps: &str| {
            let p = dossier.join(nom);
            std::fs::write(&p, format!("#!/bin/sh\n{corps}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            LecteurScans::new(p)
        };
        // Le script rend le contenu reçu : preuve que le fichier temporaire est bien celui déposé.
        let bon = script("bon", "printf '1\\t0\\t0\\t10\\t0\\t'; cat \"$1\"; echo");
        assert_eq!(
            bon.lire(b"Facture 12", "pdf").await,
            Ok(vec!["Facture 12".to_string()])
        );
        assert!(script("casse", "exit 3").lire(b"x", "png").await.is_err());
        assert!(LecteurScans::new(dossier.join("absent"))
            .lire(b"x", "png")
            .await
            .is_err());
        // Demande abandonnée pendant la lecture : la copie de la facture ne reste pas sur le disque.
        let temoin = dossier.join("chemin");
        let lent = script(
            "lent",
            &format!("echo \"$1\" > {}; exec sleep 30", temoin.display()),
        );
        let lecture =
            tokio::time::timeout(Duration::from_secs(3), lent.lire(b"Facture 13", "pdf")).await;
        assert!(lecture.is_err());
        let copie = std::fs::read_to_string(&temoin).unwrap();
        assert!(copie.contains("ent-ocr-") && !Path::new(copie.trim()).exists());
        std::fs::remove_dir_all(&dossier).unwrap();
    }
}
