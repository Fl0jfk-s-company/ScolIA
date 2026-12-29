//! Élèves restés sans lieu de stage (STG-159) : `/web/stages/accueil`. Classe d'accueil, permanence ou travail
//! donné ; leur emploi du temps de la période le montre.

use ent_types::stages_accueil::*;
use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_en_phrase};

#[component]
pub fn PageAccueil() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().stages_accueils().await }
    });
    let classes = LocalResource::new(|| async {
        session::client()
            .classes(aujourdhui())
            .await
            .unwrap_or_default()
    });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let mode = RwSignal::new("permanence".to_string());
    let classe = RwSignal::new(String::new());
    let consigne = RwSignal::new(String::new());
    let ajouter = move |_| {
        let (Some((eleve_id, _)), Ok(d), Ok(a)) = (
            eleve.get_untracked(),
            du.get_untracked().parse(),
            au.get_untracked().parse(),
        ) else {
            ecriture
                .erreur
                .set(Some("Choisissez un élève et les deux dates.".to_string()));
            return;
        };
        let m = mode.get_untracked();
        let b = AccueillirBody {
            eleve_id,
            du: d,
            au: a,
            classe_id: (m == "classe")
                .then(|| Uuid::parse_str(&classe.get_untracked()).ok())
                .flatten(),
            mode: m,
            consigne: Some(consigne.get_untracked()).filter(|c| !c.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().stages_accueillir(&b).await?;
            Ok("Accueil enregistré.".to_string())
        });
    };
    let modes = vec![
        ("permanence".to_string(), "En permanence".to_string()),
        (
            "classe".to_string(),
            "Dans une classe d'accueil".to_string(),
        ),
        ("travail".to_string(), "Travail à faire".to_string()),
    ];
    view! {
        <Title text="Accueil des élèves sans stage"/>
        <EnTetePage
            surtitre="Stages".to_string()
            titre="Élèves sans lieu de stage".to_string()
            sous_titre="Où ils sont pendant la période, et ce qu'ils y font.".to_string()
        >
            <LienBouton href="/web/stages" variante=Variante::Secondaire>"Retour aux stages"</LienBouton>
        </EnTetePage>
        <RetourEcriture ecriture=ecriture/>
        <div class="stg-carte">
            {move || eleve.get().map(|(_, nom)| view! { <p><strong>{nom}</strong></p> })}
            <RechercheEleve id="stg-ac-eleve".to_string() libelle="Élève".to_string()
                on_choisir=Callback::new(move |e: (Uuid, String)| eleve.set(Some(e)))/>
            <ChampTexte id="stg-ac-du" libelle="Du".to_string() valeur=du genre="date"/>
            <ChampTexte id="stg-ac-au" libelle="Au".to_string() valeur=au genre="date"/>
            <Selection id="stg-ac-mode" libelle="Accueil".to_string() valeur=mode options=modes/>
            {move || (mode.get() == "classe").then(|| {
                let mut o = vec![(String::new(), "Choisir la classe…".to_string())];
                o.extend(classes.get().unwrap_or_default().into_iter().map(|c| (c.id.to_string(), c.code)));
                view! { <Selection id="stg-ac-classe" libelle="Classe".to_string() valeur=classe options=o/> }
            })}
            <ChampTexte id="stg-ac-consigne" libelle="Consigne (facultatif)".to_string() valeur=consigne/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(ajouter)>"Enregistrer l'accueil"</Bouton>
        </div>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Personne" message="Aucun élève accueilli en ce moment ni à venir."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="stg-liste">
                    {l.into_iter().map(|a| {
                        let id = a.id;
                        let retirer = move |_| ecriture.lancer(async move {
                            session::client().stages_retirer_accueil(id).await?;
                            Ok("Accueil retiré.".to_string())
                        });
                        let ou = match a.mode.as_str() {
                            "classe" => format!("classe {}", a.classe.unwrap_or_default()),
                            "permanence" => "permanence".to_string(),
                            _ => "travail à faire".to_string(),
                        };
                        view! {
                            <li class="stg-carte">
                                <p><strong>{a.eleve}</strong>" · "{ou}</p>
                                <p>{format!("Du {} au {}", date_en_phrase(a.du), date_en_phrase(a.au))}</p>
                                {a.consigne.map(|c| view! { <p class="texte-attenue">{c}</p> })}
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(retirer)>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}
