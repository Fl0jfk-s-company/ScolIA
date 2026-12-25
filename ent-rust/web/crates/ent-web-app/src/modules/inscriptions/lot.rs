//! Valider les réinscriptions prêtes en une fois (EQ038) et relancer les pièces manquantes par
//! famille (EQ040). Rien n'est coché d'avance pour la validation ; rien ne part sans un clic.

use ent_web_api::types_inscriptions::{LotValidationBody, RelanceFamillesBody};
use ent_web_api::ApiError;
use ent_web_ui::{use_notifications, Alerte, Bouton, Case, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use super::message_echec;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Clés cochées d'une liste de cases.
pub fn cochees<T: Clone>(cases: &[(T, bool)]) -> Vec<T> {
    cases.iter().filter(|c| c.1).map(|c| c.0.clone()).collect()
}

#[component]
pub fn PretsAValider(campagne_id: Uuid) -> impl IntoView {
    let prets =
        LocalResource::new(
            move || async move { session::client().dossiers_prets(campagne_id).await },
        );
    let recharger = Callback::new(move |_| prets.refetch());
    let notifications = use_notifications();
    let erreur = RwSignal::new(None::<String>);
    view! {
        {move || match prets.get() {
            None => view! { <Squelette lignes=2 libelle="Recherche des dossiers prêts…"/> }.into_any(),
            // Sans le droit de valider, la section n'apparaît pas.
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => {
                let cases: Vec<(Uuid, String, RwSignal<bool>)> = l
                    .into_iter()
                    .map(|d| {
                        let niveau = d.niveau.unwrap_or_else(|| "niveau non précisé".into());
                        let impaye = if d.impaye { " — facture impayée depuis plus de 30 jours" } else { "" };
                        (d.dossier_id, format!("{} ({niveau}){impaye}", d.eleve), RwSignal::new(false))
                    })
                    .collect();
                let n = cases.len();
                let lues = StoredValue::new(
                    cases.iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(),
                );
                let valider = Callback::new(move |_| {
                    let choix = lues.with_value(|v| {
                        cochees(&v.iter().map(|(id, s)| (*id, s.get_untracked())).collect::<Vec<_>>())
                    });
                    if choix.is_empty() {
                        erreur.set(Some("Cochez au moins un dossier.".into()));
                        return;
                    }
                    erreur.set(None);
                    spawn_local(async move {
                        let b = LotValidationBody { dossiers: choix };
                        match session::client().valider_lot(campagne_id, &b).await {
                            Ok(r) => {
                                notifications.succes(format!("{} inscription(s) validée(s).", r.valides));
                                if let Some(refus) = r.refus.first() {
                                    notifications.info(format!(
                                        "{} dossier(s) non validé(s) : {}",
                                        r.refus.len(),
                                        refus.motif
                                    ));
                                }
                                recharger.run(());
                            }
                            Err(e) => erreur.set(Some(message_echec(e))),
                        }
                    })
                });
                view! {
                    <section aria-labelledby="ins-prets" class="pile carte">
                        <h2 id="ins-prets">{format!("Prêts à valider : {n}")}</h2>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            lues.with_value(|v| v.iter().for_each(|(_, s)| s.set(true)))
                        })>"Tout cocher"</Bouton>
                        {cases.into_iter().map(|(id, libelle, coche)| view! {
                            <Case id=format!("pret-{id}") libelle=libelle coche=coche/>
                        }).collect_view()}
                        <Bouton variante=Variante::Primaire on_click=valider>"Valider les dossiers cochés"</Bouton>
                    </section>
                }.into_any()
            }
        }}
    }
}

#[component]
pub fn RelancesFamilles() -> impl IntoView {
    let relances = LocalResource::new(|| async { session::client().relances_familles().await });
    let recharger = Callback::new(move |_| relances.refetch());
    let notifications = use_notifications();
    let erreur = RwSignal::new(None::<String>);
    view! {
        {move || match relances.get() {
            None => view! { <Squelette lignes=2 libelle="Préparation des relances…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => {
                let cases: Vec<(String, String, RwSignal<bool>)> = l
                    .into_iter()
                    .map(|f| {
                        let texte = format!(
                            "{} : {} — {} pièce(s)",
                            f.email,
                            f.enfants.join(", "),
                            f.pieces
                        );
                        (f.email, texte, RwSignal::new(true))
                    })
                    .collect();
                let n = cases.len();
                let lues = StoredValue::new(
                    cases.iter().map(|c| (c.0.clone(), c.2)).collect::<Vec<_>>(),
                );
                let envoyer = Callback::new(move |_| {
                    let emails = lues.with_value(|v| {
                        cochees(&v.iter().map(|(e, s)| (e.clone(), s.get_untracked())).collect::<Vec<_>>())
                    });
                    if emails.is_empty() {
                        return;
                    }
                    spawn_local(async move {
                        let b = RelanceFamillesBody { emails };
                        match session::client().relancer_familles(&b).await {
                            Ok(r) => {
                                notifications.succes(format!("{} famille(s) relancée(s).", r.familles));
                                if !r.echecs.is_empty() {
                                    notifications.info(format!(
                                        "Message non parti pour : {}",
                                        r.echecs.join(", ")
                                    ));
                                }
                                recharger.run(());
                            }
                            Err(e) => erreur.set(Some(message_echec(e))),
                        }
                    })
                });
                view! {
                    <details class="carte pile">
                        <summary>{format!("Pièces manquantes : {n} famille(s) à relancer")}</summary>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        {cases.into_iter().enumerate().map(|(i, (_, texte, coche))| view! {
                            <Case id=format!("relance-{i}") libelle=texte coche=coche/>
                        }).collect_view()}
                        <Bouton variante=Variante::Primaire on_click=envoyer>"Envoyer les relances cochées"</Bouton>
                    </details>
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_cases_cochees() {
        assert_eq!(cochees(&[(1, true), (2, false), (3, true)]), vec![1, 3]);
    }
}
