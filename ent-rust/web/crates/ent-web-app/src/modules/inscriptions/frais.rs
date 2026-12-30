//! I7 : facturer les frais d'inscription ou l'acompte depuis le dossier, et voir s'ils sont réglés. La pièce suit la
//! facturation ordinaire (émission, paiement) ; la condition de confirmation se remplit quand elle est soldée.

use ent_web_api::FraisInscriptionBody;
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Selection, Taille, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

fn libelle_nature(n: &str) -> &'static str {
    if n == "acompte" {
        "Acompte"
    } else {
        "Frais d'inscription"
    }
}

#[component]
pub fn PanneauFrais(dossier_id: Uuid) -> impl IntoView {
    let factures =
        LocalResource::new(
            move || async move { session::client().inscription_frais(dossier_id).await },
        );
    let articles =
        LocalResource::new(|| async move { session::client().articles_finances().await });
    let nature = RwSignal::new("acompte".to_string());
    let article = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| factures.refetch()));
    let facturer = move |_| {
        let Ok(article_id) = article.get_untracked().parse::<Uuid>() else {
            return ecriture.erreur.set(Some("Choisissez un article.".into()));
        };
        let montant_centimes = match centimes_depuis_saisie(&montant.get_untracked()) {
            Ok(m) => m,
            Err(e) => return ecriture.erreur.set(Some(e)),
        };
        let b = FraisInscriptionBody {
            nature: nature.get_untracked(),
            article_id,
            montant_centimes,
        };
        ecriture.lancer(async move {
            session::client()
                .inscription_facturer_frais(dossier_id, &b)
                .await
                .map(|_| "Pièce préparée dans la facturation.".to_string())
        });
    };
    view! {
        // Sans le droit de voir la facturation, le panneau n'apparaît pas.
        {move || match (factures.get(), articles.get()) {
            (Some(Ok(liste)), Some(Ok(arts))) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                    .chain(arts.into_iter().filter(|a| a.actif).map(|a| (a.id.to_string(), a.libelle)))
                    .collect();
                view! {
                    <details class="carte">
                        <summary>"Frais d'inscription et acompte"</summary>
                        <div class="pile">
                            {liste.into_iter().map(|f| {
                                let pieces = if f.pieces.is_empty() { "à émettre".to_string() } else { f.pieces.join(", ") };
                                view! {
                                    <Alerte niveau={if f.regle { Niveau::Succes } else { Niveau::Info }}
                                        titre={format!("{} : {} ({pieces}), {}", libelle_nature(&f.nature), euros(f.montant_centimes), if f.regle { "réglé" } else { "en attente de paiement" })}/>
                                }
                            }).collect_view()}
                            <Selection id="ins-frais-nature" libelle="Nature" valeur=nature
                                options={vec![("acompte".to_string(), "Acompte".to_string()), ("frais".to_string(), "Frais d'inscription".to_string())]}/>
                            <Selection id="ins-frais-article" libelle="Article de facturation" valeur=article options=options/>
                            <ChampTexte id="ins-frais-montant" libelle="Montant (€)" valeur=montant inputmode="decimal" autocomplete="off"/>
                            <RetourEcriture ecriture=ecriture/>
                            <Bouton taille=Taille::Compacte variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(facturer)>"Facturer"</Bouton>
                        </div>
                    </details>
                }.into_any()
            }
            _ => ().into_any(),
        }}
    }
}
