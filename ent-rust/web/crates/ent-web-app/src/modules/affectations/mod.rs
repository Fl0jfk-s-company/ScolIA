//! `/web/referentiel/a-affecter` : élèves scolarisés sans classe, affectés en lot (STR-65, STR-68).
//! Aperçu exact avant d'écrire ; le serveur ne déplace jamais un élève déjà dans une autre classe.

use ent_web_api::{ApiError, LotAffectationBody};
use ent_web_ui::{
    use_notifications, AccesRefuse, Alerte, Bouton, Case, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

#[component]
pub fn PageAAffecter() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let client = session::client();
        let file = client.eleves_a_affecter().await?;
        let classes = client.classes(aujourdhui()).await?;
        Ok::<_, ApiError>((file, classes))
    });
    let recharger = Callback::new(move |_| donnees.refetch());
    view! {
        <Title text="Élèves à affecter"/>
        <EnTetePage titre="Élèves à affecter".to_string() sous_titre="Élèves scolarisés aujourd'hui qui n'ont pas de classe".to_string()/>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Réservé à la gestion des classes."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok((f, _))) if f.sans_classe.is_empty() => view! {
                <EtatVide titre="Tout le monde a une classe" message="Aucun élève scolarisé n'est sans classe aujourd'hui."/>
            }.into_any(),
            Some(Ok((f, _))) if f.noms.is_empty() => view! {
                <EtatVide titre="Élèves sans classe" message=format!("{} élève(s) sans classe. Le droit de gérer les classes est nécessaire pour les affecter.", f.sans_classe.len())/>
            }.into_any(),
            Some(Ok((f, classes))) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une classe".to_string()))
                    .chain(classes.iter().map(|c| (c.id.to_string(), c.libelle.clone())))
                    .collect();
                view! { <Liste eleves=f.noms classes=options recharger=recharger/> }.into_any()
            }
        }}
    }
}

#[component]
fn Liste(
    eleves: Vec<(Uuid, String)>,
    classes: Vec<(String, String)>,
    recharger: Callback<()>,
) -> impl IntoView {
    let notifications = use_notifications();
    let classe = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let confirmer = RwSignal::new(false);
    let resume = RwSignal::new(String::new());
    let prepare = StoredValue::new(None::<LotAffectationBody>);
    let cases: Vec<(Uuid, String, RwSignal<bool>)> = eleves
        .into_iter()
        .map(|(id, nom)| (id, nom, RwSignal::new(false)))
        .collect();
    let choix = StoredValue::new(cases.clone());
    let apercu = Callback::new(move |_| {
        let Ok(classe_id) = classe.get_untracked().parse::<Uuid>() else {
            return erreur.set(Some("Choisissez la classe.".into()));
        };
        let ids: Vec<Uuid> = choix.with_value(|v| {
            v.iter()
                .filter(|c| c.2.get_untracked())
                .map(|c| c.0)
                .collect()
        });
        if ids.is_empty() {
            return erreur.set(Some("Cochez au moins un élève.".into()));
        }
        erreur.set(None);
        let b = LotAffectationBody {
            classe_id,
            eleves: ids,
            date_effet: None,
            apercu: true,
        };
        spawn_local(async move {
            match session::client().affecter_en_lot(&b).await {
                Ok(r) => {
                    resume.set(format!(
                        "{} élève(s) seront affectés, {} y sont déjà, {} ne peuvent pas l'être.",
                        r.affectes.len(),
                        r.deja_dans_la_classe.len(),
                        r.refuses.len()
                    ));
                    prepare.set_value(Some(b));
                    confirmer.set(true);
                }
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });
    let appliquer = Callback::new(move |_| {
        let Some(mut b) = prepare.get_value() else {
            return;
        };
        b.apercu = false;
        confirmer.set(false);
        spawn_local(async move {
            match session::client().affecter_en_lot(&b).await {
                Ok(r) => {
                    notifications.succes(format!("{} élève(s) affecté(s).", r.affectes.len()));
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(e.message_utilisateur())),
            }
        })
    });
    view! {
        <section class="pile carte" aria-labelledby="aff-titre">
            <h2 id="aff-titre">{format!("{} élève(s) sans classe", cases.len())}</h2>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                choix.with_value(|v| v.iter().for_each(|c| c.2.set(true)))
            })>"Tout cocher"</Bouton>
            <fieldset class="pile">
                <legend class="ui-sr">"Élèves à affecter"</legend>
                {cases.iter().map(|(id, nom, coche)| view! {
                    <Case id=format!("aff-{id}") libelle=nom.clone() coche=*coche/>
                }).collect_view()}
            </fieldset>
            <Selection id="aff-classe" libelle="Classe" valeur=classe options=classes/>
            <Bouton variante=Variante::Secondaire on_click=apercu>"Voir l'aperçu"</Bouton>
        </section>
        <Dialogue ouvert=confirmer titre="Affecter à la classe" id="aff-confirmer">
            <p>{move || resume.get()}</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=appliquer>"Affecter"</Bouton>
            </div>
        </Dialogue>
    }
}
