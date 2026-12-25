//! Message libre à un transporteur du dossier : aperçu exact, puis envoi confirmé. L'adresse vient de
//! l'annuaire ; aucun nom d'élève ne doit y figurer.

use ent_web_api::MessageTransporteurDto;
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::session;

#[component]
pub fn MessageTransporteur(id: Uuid, devis_de: Vec<Uuid>, ecriture: Ecriture) -> impl IntoView {
    let choix =
        LocalResource::new(
            move || async move { session::client().voyage_prestataires_choix(id).await },
        );
    let destinataire = RwSignal::new(String::new());
    let objet = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let apercu = RwSignal::new(None::<MessageTransporteurDto>);
    let devis_de = StoredValue::new(devis_de);
    // Toute retouche invalide l'aperçu : on confirme exactement ce qu'on a relu.
    Effect::new(move |_| {
        destinataire.track();
        objet.track();
        message.track();
        apercu.set(None);
    });
    let demander = move |envoyer: bool| {
        let Ok(p) = Uuid::parse_str(&destinataire.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez le transporteur.".into()));
            return;
        };
        let (o, m) = (objet.get_untracked(), message.get_untracked());
        if envoyer {
            ecriture.lancer(async move {
                let r = session::client()
                    .voyage_message_transporteur(id, p, &o, &m, true)
                    .await?;
                Ok(if r.statut.as_deref() == Some("envoye") {
                    format!("Message envoyé à {}.", r.destinataire)
                } else {
                    format!(
                        "Message à {} enregistré, en attente d'envoi.",
                        r.destinataire
                    )
                })
            });
        } else {
            ecriture.erreur.set(None);
            leptos::task::spawn_local(async move {
                match session::client()
                    .voyage_message_transporteur(id, p, &o, &m, false)
                    .await
                {
                    Ok(a) => {
                        let _ = apercu.try_set(Some(a));
                    }
                    Err(e) => ecriture.erreur.set(Some(message_echec(e))),
                }
            });
        }
    };
    view! {
        {move || choix.get().and_then(Result::ok).map(|v| {
            let avec_devis = devis_de.get_value();
            let mut options = vec![(String::new(), "Choisir…".to_string())];
            options.extend(v.into_iter()
                .filter(|c| c.joignable && (c.demande_envoyee || avec_devis.contains(&c.id)))
                .map(|c| (c.id.to_string(), c.raison_sociale)));
            (options.len() > 1).then(|| view! {
                <details class="voy-registre">
                    <summary>"Écrire à un transporteur"</summary>
                    <Selection id="voy-msg-presta" libelle="Transporteur" valeur=destinataire options=options/>
                    <ChampTexte id="voy-msg-objet" libelle="Objet" valeur=objet/>
                    <ZoneTexte id="voy-msg-texte" libelle="Message (sans nom d'élève)" valeur=message/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demander(false))>"Voir le message"</Bouton>
                    {move || apercu.get().map(|a| view! {
                        <div class="voy-motif">
                            <p>{format!("À : {}", a.destinataire)}</p>
                            <p><strong>{a.objet}</strong></p>
                            <pre class="voy-circulaire">{a.corps}</pre>
                            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                demander(true);
                                apercu.set(None);
                            })>"Confirmer l'envoi"</Bouton>
                        </div>
                    })}
                </details>
            })
        })}
    }
}
