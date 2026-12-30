//! **Rentrée et fin d'année** du CDI : cartes d'une classe, campagne de retour et reprise des prêts en cours.
//! Le bilan ne montre que des nombres par classe (R-CDI4).

use ent_types::cdi_campagne::*;
use ent_web_ui::{Bouton, ChampTexte, Confirmation, Selection, Variante, ZoneTexte};
use leptos::prelude::*;

use super::modele::DroitsCdi;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

const CATEGORIES: [(&str, &str); 3] = [
    ("eleve_college", "Élève de collège"),
    ("eleve_lycee", "Élève de lycée"),
    ("eleve_interne", "Élève interne"),
];

fn categories() -> Vec<(String, String)> {
    super::options_de(&CATEGORIES, None)
}

#[component]
pub fn Annee(droits: DroitsCdi) -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Cartes ecriture=ecriture/>
        <Campagne ecriture=ecriture/>
        {droits.exemplaires.then(|| view! { <Reprise ecriture=ecriture/> })}
    }
}

#[component]
fn Cartes(ecriture: Ecriture) -> impl IntoView {
    let classes =
        LocalResource::new(|| async { session::client().mes_classes(aujourdhui()).await });
    let classe = RwSignal::new(String::new());
    let categorie = RwSignal::new("eleve_college".to_string());
    let planche = RwSignal::new(None::<PlancheCdiDto>);
    let refaire = RwSignal::new(false);
    let lancer = move |remplacer: bool| {
        let Ok(classe_id) = classe.get_untracked().parse() else {
            ecriture.erreur.set(Some("Choisissez la classe.".into()));
            return;
        };
        let d = CartesClasseDto {
            classe_id,
            categorie: categorie.get_untracked(),
            remplacer,
        };
        planche.set(None);
        ecriture.lancer(async move {
            planche.try_set(Some(session::client().cdi_cartes_classe(&d).await?));
            Ok("Cartes prêtes : enregistrez-les, leur code ne sera plus affiché.".to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-cartes">
            <h3 id="cdi-cartes" class="vs-section-titre">"Cartes d'une classe"</h3>
            {move || classes.get().map(|r| view! {
                <Selection id="cdi-cartes-classe" libelle="Classe" valeur=classe
                    options={std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(r.unwrap_or_default().into_iter().map(|c| (c.id.to_string(), c.libelle)))
                        .collect::<Vec<_>>()}/>
            })}
            <Selection id="cdi-cartes-categorie" libelle="Catégorie d'emprunteur" valeur=categorie options=categories()/>
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| lancer(false))>"Cartes manquantes"</Bouton>
            " "
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| refaire.set(true))>"Refaire toutes les cartes"</Bouton>
            <Confirmation ouvert=refaire id="cdi-cartes-refaire" titre="Refaire toutes les cartes ?"
                message="Les cartes déjà distribuées à cette classe ne fonctionneront plus."
                libelle_confirmer="Refaire" on_confirmer=Callback::new(move |_| lancer(true))/>
            {move || planche.get().map(|p| view! {
                <p>
                    <a class="ui-btn ui-btn--secondaire" download=p.nom.clone()
                        href=format!("data:application/pdf;base64,{}", p.pdf_base64)>
                        {format!("Enregistrer les {} carte(s)", p.nombre)}</a>
                </p>
            })}
        </section>
    }
}

#[component]
fn Campagne(ecriture: Ecriture) -> impl IntoView {
    let butoir = RwSignal::new(String::new());
    let bilan = RwSignal::new(None::<(bool, BilanCampagneDto)>);
    let confirmer = RwSignal::new(false);
    let lancer = move |apercu: bool| {
        let Ok(date_butoir) = butoir.get_untracked().parse() else {
            ecriture
                .erreur
                .set(Some("Choisissez la date butoir.".into()));
            return;
        };
        let d = CampagneRetourDto {
            date_butoir,
            apercu,
        };
        ecriture.lancer(async move {
            let r = session::client().cdi_campagne_retour(&d).await?;
            bilan.try_set(Some((d.apercu, r)));
            Ok(if d.apercu {
                "Bilan prêt : rien n'est parti."
            } else {
                "Rappels envoyés."
            }
            .to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-campagne">
            <h3 id="cdi-campagne" class="vs-section-titre">"Retour de fin d'année"</h3>
            <ChampTexte id="cdi-campagne-butoir" libelle="Documents à rapporter avant le" valeur=butoir genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(true))>"Voir le bilan"</Bouton>
            " "
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer.set(true))>"Envoyer les rappels"</Bouton>
            <Confirmation ouvert=confirmer id="cdi-campagne-confirmer" titre="Envoyer les rappels ?"
                message="Chaque emprunteur qui a un compte reçoit un rappel avec la date butoir."
                libelle_confirmer="Envoyer" on_confirmer=Callback::new(move |_| lancer(false))/>
            {move || bilan.get().map(|(apercu, b)| view! {
                <p>{format!("{} emprunteur(s), {} document(s) dehors, {} sans compte à prévenir de vive voix{}.",
                    b.emprunteurs, b.documents, b.sans_compte,
                    if apercu { String::new() } else { format!(", {} rappel(s) envoyé(s)", b.envoyes) })}</p>
                <ul>{b.classes.into_iter().map(|c| view! {
                    <li>{format!("{} : {} élève(s), {} document(s)",
                        if c.classe.is_empty() { "Sans classe".to_string() } else { c.classe },
                        c.emprunteurs, c.documents)}</li>
                }).collect_view()}</ul>
            })}
        </section>
    }
}

#[component]
fn Reprise(ecriture: Ecriture) -> impl IntoView {
    let csv = RwSignal::new(String::new());
    let categorie = RwSignal::new("eleve_college".to_string());
    let resultat = RwSignal::new(None::<(bool, ResultatImportPretsDto)>);
    let confirmer = RwSignal::new(false);
    let lancer = move |apercu: bool| {
        let d = ImportPretsDto {
            csv: csv.get_untracked(),
            categorie: categorie.get_untracked(),
            apercu,
        };
        ecriture.lancer(async move {
            let r = session::client().cdi_prets_importer(&d).await?;
            resultat.try_set(Some((d.apercu, r)));
            Ok(if d.apercu {
                "Aperçu prêt : rien n'a été écrit."
            } else {
                "Reprise terminée."
            }
            .to_string())
        });
    };
    view! {
        <section aria-labelledby="cdi-reprise">
            <h3 id="cdi-reprise" class="vs-section-titre">"Reprendre les prêts en cours"</h3>
            <ZoneTexte id="cdi-reprise-csv" libelle="Contenu du fichier" valeur=csv
                aide="En-tête : code_barres;nom;prenom;date_naissance;ine;date_pret;date_retour. L'INE suffit ; sinon nom, prénom et naissance."/>
            <Selection id="cdi-reprise-categorie" libelle="Catégorie des élèves sans carte" valeur=categorie options=categories()/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| lancer(true))>"Aperçu"</Bouton>
            " "
            <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| confirmer.set(true))>"Reprendre"</Bouton>
            <Confirmation ouvert=confirmer id="cdi-reprise-confirmer" titre="Reprendre ces prêts ?"
                message="Les exemplaires passeront en prêt. L'aperçu montre d'abord les lignes écartées."
                libelle_confirmer="Reprendre" on_confirmer=Callback::new(move |_| lancer(false))/>
            {move || resultat.get().map(|(apercu, r)| view! {
                <p>{format!("{} : {} prêt(s), {} ligne(s) écartée(s).", if apercu { "Aperçu" } else { "Repris" }, r.prets, r.erreurs.len())}</p>
                <ul>{r.erreurs.into_iter().take(100).map(|e| view! { <li>{e}</li> }).collect_view()}</ul>
            })}
        </section>
    }
}
