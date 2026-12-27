//! Fichiers aSc Timetables et FET : proposition à vérifier avant ajout, et export de la structure.
//! Aucune règle ici : le serveur lit le fichier, rapproche les noms et décide.

use base64::Engine as _;
use ent_types::edt::{CorrespondancesEdtDto, ImportEdtLogicielBody, PropositionEdtDto};
use ent_web_ui::{Alerte, Bouton, Niveau, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::modules::import_siecle::octets_choisis;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

/// Lignes « professeur: Nom = courriel » (ou classe, matière, salle). Les lignes vides sont
/// ignorées ; une ligne incomprise est signalée par son numéro.
fn lire_correspondances(texte: &str) -> Result<CorrespondancesEdtDto, String> {
    let mut c = CorrespondancesEdtDto::default();
    for (i, ligne) in texte.lines().enumerate() {
        if ligne.trim().is_empty() {
            continue;
        }
        let erreur = || {
            format!(
                "Correspondance ligne {} : écrivez « professeur: nom du fichier = valeur ».",
                i + 1
            )
        };
        let (genre, reste) = ligne.split_once(':').ok_or_else(erreur)?;
        let (nom, valeur) = reste.split_once('=').ok_or_else(erreur)?;
        let table = match genre.trim().to_lowercase().as_str() {
            "professeur" => &mut c.professeurs,
            "classe" => &mut c.classes,
            "matière" | "matiere" => &mut c.matieres,
            "salle" => &mut c.salles,
            _ => return Err(erreur()),
        };
        let (nom, valeur) = (nom.trim(), valeur.trim());
        if nom.is_empty() || valeur.is_empty() {
            return Err(erreur());
        }
        table.insert(nom.to_string(), valeur.to_string());
    }
    Ok(c)
}

/// Créneaux que l'application ajouterait : rien tant qu'il reste un conflit.
fn a_ajouter(p: &PropositionEdtDto) -> usize {
    if p.dry_run && p.conflits.is_empty() {
        p.nouveaux.len()
    } else {
        0
    }
}

fn liste(titre: &'static str, lignes: Vec<String>) -> Option<impl IntoView> {
    (!lignes.is_empty()).then(|| {
        view! {
            <h3>{format!("{titre} ({})", lignes.len())}</h3>
            <ul class="ui-liste">
                {lignes.into_iter().map(|l| view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal"><span class="ui-liste__detail">{l}</span></div>
                    </li>
                }).collect_view()}
            </ul>
        }
    })
}

#[component]
pub fn ImportLogiciel() -> impl IntoView {
    let champ = NodeRef::<leptos::html::Input>::new();
    let format = RwSignal::new("asc".to_string());
    let correspondances = RwSignal::new(String::new());
    let proposition = RwSignal::new(None::<PropositionEdtDto>);
    // Le corps de la dernière lecture : l'ajout porte sur le fichier qui a été montré.
    let corps = RwSignal::new(None::<ImportEdtLogicielBody>);
    let erreur = RwSignal::new(None::<String>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let oublier = move || {
        proposition.set(None);
        corps.set(None);
    };
    Effect::new(move |_| {
        format.track();
        correspondances.track();
        oublier();
    });
    let lire = move |_| {
        let Some(c) = champ.get_untracked() else {
            return;
        };
        if ecr.en_cours.get_untracked() {
            return;
        }
        erreur.set(None);
        oublier();
        ecr.en_cours.set(true);
        let format = format.get_untracked();
        let texte = correspondances.get_untracked();
        spawn_local(async move {
            let resultat = async {
                let correspondances = lire_correspondances(&texte)?;
                let (_, octets) = octets_choisis(&c)
                    .await?
                    .ok_or_else(|| "Choisissez le fichier à lire.".to_string())?;
                let b = ImportEdtLogicielBody {
                    format,
                    contenu_b64: base64::engine::general_purpose::STANDARD.encode(octets),
                    correspondances,
                    dry_run: true,
                };
                let p = session::client()
                    .importer_edt_logiciel(&b)
                    .await
                    .map_err(message_echec)?;
                Ok::<_, String>((b, p))
            }
            .await;
            match resultat {
                Ok((b, p)) => {
                    corps.set(Some(b));
                    proposition.set(Some(p));
                    ecr.annonce
                        .set("Proposition prête : rien n'a encore été ajouté.".into());
                }
                Err(m) => erreur.set(Some(m)),
            }
            ecr.en_cours.set(false);
        });
    };
    let ajouter = move |_| {
        let Some(mut b) = corps.get_untracked() else {
            return;
        };
        b.dry_run = false;
        ecr.lancer(async move {
            let p = session::client().importer_edt_logiciel(&b).await?;
            let message = format!("{} créneau(x) ajouté(s).", p.ajoutes);
            proposition.set(Some(p));
            Ok(message)
        });
    };
    let exporter = move |cible: &'static str| {
        ecr.lancer(async move {
            let f = session::client().exporter_edt_structure(cible).await?;
            if let Err(m) =
                enregistrer_telechargement(&f.nom_fichier, "application/xml", f.contenu.as_bytes())
            {
                erreur.set(Some(m));
                return Ok("Le fichier n'a pas été enregistré.".to_string());
            }
            Ok(format!("Fichier {} préparé.", f.nom_fichier))
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="edt-log-titre">
            <h2 id="edt-log-titre">"aSc Timetables et FET"</h2>
            <p class="texte-attenue">"Lecture expérimentale : relisez la proposition. L'import ajoute des créneaux, il n'en modifie et n'en supprime aucun. Les cours en groupe, à plusieurs classes ou à plusieurs professeurs sont listés et restent à saisir."</p>
            <RetourEcriture ecriture=ecr/>
            <Selection id="edt-log-format" libelle="Format du fichier" valeur=format options=vec![
                ("asc".to_string(), "aSc Timetables (XML)".to_string()),
                ("fet".to_string(), "FET (.fet avec les placements)".to_string()),
                ("fet_csv".to_string(), "FET (emploi du temps CSV)".to_string()),
            ]/>
            <div class="ui-champ">
                <label class="ui-champ__libelle" for="edt-log-fichier">"Fichier du logiciel"</label>
                <input id="edt-log-fichier" class="ui-champ__controle" type="file" accept=".xml,.fet,.csv" node_ref=champ on:change=move |_| oublier()/>
            </div>
            <ZoneTexte id="edt-log-corr" libelle="Correspondances (une par ligne, par exemple « professeur: Nom du fichier = courriel », « classe: 6e A = 6A »)" valeur=correspondances/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(lire)>"Lire le fichier"</Bouton>
            {move || proposition.get().map(|p| a_ajouter(&p)).filter(|n| *n > 0).map(|n| view! {
                <Bouton en_cours=ecr.en_cours on_click=Callback::new(ajouter)>
                    {format!("Ajouter les {n} nouveau(x) créneau(x)")}
                </Bouton>
            })}
            {move || proposition.get().map(|p| view! {
                <p>{format!("{} séance(s) lue(s), {} déjà en place.", p.lues, p.deja_presents)}</p>
                {(!p.conflits.is_empty()).then(|| view! {
                    <p>"Rien ne sera ajouté tant qu'il reste un conflit."</p>
                })}
                {liste("Conflits", p.conflits)}
                {liste("Nouveaux créneaux", p.nouveaux)}
                {liste("Non repris", p.ecartees)}
                {liste("En place mais absents du fichier (conservés)", p.absents_du_fichier)}
            })}
            <h3>"Exporter la structure (classes, professeurs, matières, salles)"</h3>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| exporter("asc"))>"Exporter pour aSc Timetables"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| exporter("fet"))>"Exporter pour FET"</Bouton>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correspondances_lues_ou_refusees() {
        let c =
            lire_correspondances("professeur: M. Exemple = a@exemple.test\n\nclasse: 6e A = 6A")
                .unwrap();
        assert_eq!(
            c.professeurs.get("M. Exemple").map(String::as_str),
            Some("a@exemple.test")
        );
        assert_eq!(c.classes.get("6e A").map(String::as_str), Some("6A"));
        assert!(lire_correspondances("professeur M. Exemple").is_err());
        assert!(lire_correspondances("élève: a = b").is_err());
    }

    #[test]
    fn rien_a_ajouter_avec_un_conflit_ou_apres_ajout() {
        let mut p = PropositionEdtDto {
            dry_run: true,
            nouveaux: vec!["a".into()],
            ..Default::default()
        };
        assert_eq!(a_ajouter(&p), 1);
        p.conflits.push("x".into());
        assert_eq!(a_ajouter(&p), 0);
        p.conflits.clear();
        p.dry_run = false;
        assert_eq!(a_ajouter(&p), 0);
    }
}
