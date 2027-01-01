//! Centre de notifications (`/web/mes-notifications`) : les notifications reçues dans l'ENT, regroupées par
//! jour, les non lues dites en mots. Route d'`ent-api` : `GET /notifications` (les 100 plus récentes, de
//! l'établissement de la session). La liste des notifications est en lecture seule ; les avis du socle 8 (accusé, raison) sont dans `avis`. Les préférences de canaux restent sur `/web/notifications`.

mod avis;
pub mod modele;

use ent_web_ui::{Annonce, Badge, EnTetePage, EtatVide, LienBouton, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::{date_complete, date_heure_paris};
use modele::{lien_action, lien_eleve, par_jour, resume};

#[component]
pub fn PageCentreNotifications() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().mes_notifications_recues().await });
    let droits = use_droits();
    let annonce = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(l)) = liste.get() {
            annonce.set(resume(&l));
        }
    });
    view! {
        <Title text="Mes notifications reçues"/>
        <EnTetePage
            titre="Notifications reçues".to_string()
            sous_titre="Ce que l'établissement vous a signalé dans l'ENT.".to_string()
        >
            <LienBouton href=navigation::NOTIFICATIONS variante=Variante::Secondaire>"Régler mes notifications"</LienBouton>
            <LienBouton href=navigation::MESSAGES_A_TOUS variante=Variante::Secondaire>"Messages à tous"</LienBouton>
            <LienBouton href=navigation::ALERTES_URGENCE variante=Variante::Secondaire>"Alertes"</LienBouton>
        </EnTetePage>
        <Annonce message=annonce/>
        <avis::MesAvis/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des notifications…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }
                    .into_any()
            }
            Some(Ok(l)) if l.is_empty() => {
                view! { <EtatVide titre="Aucune notification" message="Vous n'avez rien reçu pour le moment.".to_string()/> }
                    .into_any()
            }
            Some(Ok(l)) => {
                let personnel = droits.get().personnel;
                view! {
                    <p class="qualite-compteur">{resume(&l)}</p>
                    {par_jour(&l)
                        .into_iter()
                        .map(|(jour, v)| {
                            view! {
                                <section class="cn-jour">
                                    <h2>{date_complete(jour)}</h2>
                                    <ul class="qualite-liste">
                                        {v
                                            .into_iter()
                                            .map(|n| {
                                                let lien = lien_eleve(&n, personnel);
                                                let action = lien_action(&n.kind);
                                                view! {
                                                    <li class="qualite-carte">
                                                        <p class="qualite-carte__entete">
                                                            <strong>{n.titre.clone()}</strong>
                                                            {(!n.lu).then(|| view! { <Badge libelle="Non lue".to_string() ton=TonEtat::Info/> })}
                                                        </p>
                                                        <p>{n.corps.clone()}</p>
                                                        <p class="msg-suivi-eleve">{date_heure_paris(n.created_at)}</p>
                                                        {action.map(|(h, l)| view! { <a href=h>{l}</a> })}
                                                        {lien.map(|h| view! { <a href=h>"Ouvrir la fiche de l'élève"</a> })}
                                                    </li>
                                                }
                                            })
                                            .collect_view()}
                                    </ul>
                                </section>
                            }
                        })
                        .collect_view()}
                }
                    .into_any()
            }
        }}
    }
}
