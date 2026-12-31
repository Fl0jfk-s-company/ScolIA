//! Socle 9, suite : `/web/imports/suivi`. Tableau de bord des échanges, comparaison de deux fichiers, élèves absents d'un
//! fichier complet, acceptation en bloc, effectifs datés, registre des élèves, dossier de transfert, abonnements de
//! calendrier. Aucune règle métier ici : le serveur décide et dit non.

use ent_types::echanges_ecrans::LotImportResumeDto;
use ent_types::echanges_suivi::*;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::surendettement::jour_valide;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

pub const ADRESSE_SUIVI_ECHANGES: &str = "/web/imports/suivi";

#[component]
pub fn PageSuiviEchanges() -> impl IntoView {
    view! {
        <Title text="Suivi des échanges"/>
        <EnTetePage titre="Suivi des échanges de données"
            sous_titre="Ce qui est entré et sorti, ce qui attend une décision".to_string()/>
        <Tableau/>
        <Lots/>
        <Exports/>
        <Abonnements/>
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let t = LocalResource::new(|| async { session::client().echanges_tableau().await });
    view! {
        <section class="pile" aria-labelledby="sui-tab">
            <h2 id="sui-tab" class="vs-section-titre">"Tableau de bord"</h2>
            {move || match t.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé aux personnes qui gèrent les imports."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| t.refetch())/> }.into_any(),
                Some(Ok(t)) => view! {
                    {t.alertes.iter().map(|a| {
                        let niveau = if a.niveau == "alerte" { Niveau::Avertissement } else { Niveau::Info };
                        view! { <Alerte niveau=niveau titre=a.message.clone()/> }
                    }).collect_view()}
                    {t.alertes.is_empty().then(|| view! { <p>"Aucune alerte."</p> })}
                    <table>
                        <caption class="ui-sr">"Flux d'échanges de données"</caption>
                        <thead><tr><th scope="col">"Flux"</th><th scope="col">"Sens"</th><th scope="col">"Dernier passage"</th>
                            <th scope="col">"En attente"</th><th scope="col">"Lignes rejetées"</th></tr></thead>
                        <tbody>
                            {t.flux.into_iter().map(|f| view! {
                                <tr><th scope="row">{f.nom}</th><td>{f.sens}</td>
                                    <td>{f.dernier.map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_else(|| "jamais".into())}</td>
                                    <td>{f.en_attente}</td><td>{f.rejets}</td></tr>
                            }).collect_view()}
                        </tbody>
                    </table>
                    <p class="texte-attenue">{format!("Blocage d'un fichier au-delà de {} % des élèves (à partir de {} élèves) ; alerte après {} jours d'attente. Seuils modifiables dans les réglages de l'établissement.", t.seuil_volume_pct, t.effectif_min, t.alerte_attente_jours)}</p>
                }.into_any(),
            }}
        </section>
    }
}

fn option_lot(l: &LotImportResumeDto) -> (String, String) {
    (
        l.id.to_string(),
        format!("{} ({})", l.nom_fichier, l.cree_le.format("%d/%m/%Y")),
    )
}

#[component]
fn Lots() -> impl IntoView {
    let historique = LocalResource::new(|| async { session::client().imports_historique().await });
    view! {
        {move || historique.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! { <Choix lots=l/> })}
    }
}

#[component]
fn Choix(lots: Vec<LotImportResumeDto>) -> impl IntoView {
    let mut options = vec![(String::new(), "Choisir un fichier".to_string())];
    options.extend(lots.iter().map(option_lot));
    let lot = RwSignal::new(String::new());
    let autre = RwSignal::new(String::new());
    let comparaison = RwSignal::new(None::<ComparaisonLotsDto>);
    let disparus = RwSignal::new(None::<Vec<DisparuDto>>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let choisi = move || Uuid::parse_str(&lot.get_untracked()).ok();
    let comparer = move || {
        let (Some(a), Ok(b)) = (choisi(), Uuid::parse_str(&autre.get_untracked())) else {
            ecriture.manque("Choisissez les deux éléments à échanger.");
            return;
        };
        comparaison.set(None);
        ecriture.lancer(async move {
            comparaison.set(Some(session::client().imports_comparer(a, b).await?));
            Ok("Comparaison faite.".to_string())
        });
    };
    let chercher = move || {
        let Some(a) = choisi() else {
            ecriture.manque("Choisissez d'abord un élément.");
            return;
        };
        disparus.set(None);
        ecriture.lancer(async move {
            disparus.set(Some(session::client().imports_disparus(a).await?));
            Ok("Liste à jour.".to_string())
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="sui-lots">
            <h2 id="sui-lots" class="vs-section-titre">"Fichiers déposés"</h2>
            <Selection id="sui-lot".to_string() libelle="Fichier".to_string() valeur=lot options=options.clone()/>
            <Selection id="sui-autre".to_string() libelle="Comparer avec".to_string() valeur=autre options=options/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| comparer())>"Comparer les deux fichiers"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| chercher())>"Qui a disparu du fichier complet ?"</Bouton>
            {move || comparaison.get().map(|c| view! { <Comparaison c=c/> })}
            {move || disparus.get().map(|d| view! { <Disparus liste=d lot=lot ecriture=ecriture rafraichir=Callback::new(move |_| chercher())/> })}
            <Bloc lot=lot/>
        </section>
    }
}

#[component]
fn Comparaison(c: ComparaisonLotsDto) -> impl IntoView {
    let filtre = RwSignal::new(String::new());
    let modifies = StoredValue::new(c.modifies);
    view! {
        <h3>{format!("De {} à {}", c.ancien, c.recent)}</h3>
        <p>{format!("{} ajout(s) : {}", c.ajoutes.len(), c.ajoutes.join(", "))}</p>
        <p>{format!("{} retrait(s) : {}", c.retires.len(), c.retires.join(", "))}</p>
        <ChampTexte id="sui-filtre".to_string() libelle="Voir les changements d'un élève".to_string() valeur=filtre requis=false/>
        <ul>
            {move || {
                let f = filtre.get().trim().to_lowercase();
                modifies.get_value().into_iter().filter(|m| f.is_empty() || m.personne.to_lowercase().contains(&f)).take(300)
                    .map(|m| view! { <li>{format!("{} — {} : « {} » devient « {} »", m.personne, m.champ, m.avant, m.apres)}</li> })
                    .collect_view()
            }}
        </ul>
    }
}

#[component]
fn Disparus(
    liste: Vec<DisparuDto>,
    lot: RwSignal<String>,
    ecriture: Ecriture,
    rafraichir: Callback<()>,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let vide = liste.is_empty();
    view! {
        <h3>"Élèves absents du fichier"</h3>
        {vide.then(|| view! { <p>"Aucun élève présent ne manque au fichier."</p> })}
        {(!vide).then(|| view! { <ChampTexte id="sui-motif".to_string() libelle="Motif de la décision".to_string() valeur=motif requis=true/> })}
        <ul>
            {liste.into_iter().map(|d| {
                let id = d.eleve_id;
                let decider = move |decision: &'static str| Callback::new(move |_| {
                    let Ok(l) = Uuid::parse_str(&lot.get_untracked()) else { return };
                    let b = DeciderDisparuBody { eleve_id: id, decision: decision.to_string(), motif: motif.get_untracked() };
                    ecriture.lancer(async move {
                        session::client().imports_decider_disparu(l, &b).await?;
                        rafraichir.run(());
                        Ok("Décision enregistrée.".to_string())
                    });
                });
                view! {
                    <li>
                        <a href=format!("/web/eleves/{id}")>{d.eleve.clone()}</a>
                        {d.classe.map(|c| format!(" ({c})"))}
                        {d.decision.map(|x| if x == "a_sortir" { " — sortie à enregistrer sur la fiche" } else { " — toujours scolarisé" })}
                        " "
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=decider("maintenu")>"Toujours scolarisé"</Bouton>
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=decider("a_sortir")>"À sortir"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

/// ITP-21 : la même décision pour tous les écarts d'un champ.
#[component]
fn Bloc(lot: RwSignal<String>) -> impl IntoView {
    let champ = RwSignal::new("sexe".to_string());
    let classe = RwSignal::new("source_modifiee".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let decider = move |reprendre: bool| {
        let Ok(l) = Uuid::parse_str(&lot.get_untracked()) else {
            ecriture.manque("Choisissez un lot.");
            return;
        };
        let b = DeciderBlocBody {
            champ: champ.get_untracked(),
            classe: classe.get_untracked(),
            reprendre,
        };
        ecriture.lancer(async move {
            let r = session::client().imports_decider_bloc(l, &b).await?;
            Ok(if r.refus.is_empty() {
                format!("{} écart(s) traité(s).", r.traites)
            } else {
                format!(
                    "{} écart(s) traité(s), {} refusé(s) : {}",
                    r.traites,
                    r.refus.len(),
                    r.refus.join(" ; ")
                )
            })
        });
    };
    view! {
        <details>
            <summary>"Traiter tous les écarts d'un même champ"</summary>
            <p>"Les conflits et les corrections faites dans ScolIA se décident élève par élève, depuis l'aperçu du fichier."</p>
            <Selection id="sui-champ".to_string() libelle="Champ".to_string() valeur=champ options=vec![
                ("nom".to_string(), "Nom".to_string()),
                ("prenom".to_string(), "Prénom".to_string()),
                ("date_naissance".to_string(), "Date de naissance".to_string()),
                ("sexe".to_string(), "Sexe".to_string()),
            ]/>
            <Selection id="sui-classe".to_string() libelle="Nature de l'écart".to_string() valeur=classe options=vec![
                ("source_modifiee".to_string(), "Le fichier a changé".to_string()),
                ("ecart_initial".to_string(), "Différent depuis le début".to_string()),
                ("nouveau".to_string(), "Absent de la fiche".to_string()),
            ]/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(true))>"Reprendre le fichier pour tous"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| decider(false))>"Garder ScolIA pour tous"</Bouton>
        </details>
    }
}

#[component]
fn Exports() -> impl IntoView {
    let droits = use_droits();
    let date = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let destination = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let transferer = move || {
        let (Ok(id), d) = (
            Uuid::parse_str(eleve.get_untracked().trim()),
            destination.get_untracked(),
        ) else {
            ecriture.manque("Choisissez un élève.");
            return;
        };
        ecriture.lancer(async move {
            let doc = session::client().exporter_transfert(id, &d).await?;
            let octets =
                serde_json::to_vec_pretty(&doc).map_err(|e| ApiError::Decodage(e.to_string()))?;
            enregistrer_telechargement("transfert.json", "application/json", &octets)
                .map_err(ApiError::Invalide)?;
            Ok("Dossier téléchargé et inscrit au registre des exports.".to_string())
        });
    };
    view! {
        {move || droits.get().personnel.then(|| view! {
            <section class="pile carte" aria-labelledby="sui-exp">
                <h2 id="sui-exp" class="vs-section-titre">"Effectifs, registre et transfert"</h2>
                <ChampTexte id="sui-date".to_string() libelle="Effectifs au (AAAA-MM-JJ)".to_string() valeur=date requis=false/>
                {move || {
                    let d = date.get();
                    jour_valide(&d).then(|| view! {
                        <p><a href=ent_web_api::lien_export_effectifs(d.trim()) rel="external">"Télécharger les effectifs (CSV)"</a></p>
                    })
                }}
                <p><a href=ent_web_api::lien_export_registre_eleves() rel="external">"Télécharger le registre des élèves (CSV)"</a></p>
                <ChampTexte id="sui-eleve".to_string() libelle="Identifiant de l'élève (copié depuis l'adresse de sa fiche)".to_string() valeur=eleve requis=false/>
                <ChampTexte id="sui-dest".to_string() libelle="Établissement d'accueil".to_string() valeur=destination requis=false/>
                <RetourEcriture ecriture=ecriture/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| transferer())>"Produire le dossier de transfert"</Bouton>
            </section>
        })}
    }
}

/// ITP-102 : couper les flux de calendrier d'une personne.
#[component]
fn Abonnements() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().abonnes_calendriers().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="pile carte" aria-labelledby="sui-abo">
                <h2 id="sui-abo" class="vs-section-titre">"Abonnements de calendrier"</h2>
                <RetourEcriture ecriture=ecriture/>
                <ul>
                    {l.into_iter().map(|p| {
                        let user = p.user_id;
                        view! {
                            <li>
                                {format!("{} : {} agenda, {} emploi du temps. ", p.personne, p.agenda, p.emploi_du_temps)}
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                    let n = session::client().revoquer_abonnements(user).await?;
                                    Ok(format!("{n} abonnement(s) révoqué(s)."))
                                }))>"Révoquer tous ses abonnements"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}
