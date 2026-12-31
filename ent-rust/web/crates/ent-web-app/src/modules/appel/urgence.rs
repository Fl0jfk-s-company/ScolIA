//! « Urgence en classe » depuis l'appel (socle 34, SAN-308) : un geste prévient l'infirmerie et la vie scolaire et
//! rappelle les numéros d'urgence. Aucun motif, aucune donnée de santé. L'alerte ne remplace jamais l'appel au 15.

use ent_web_ui::{Alerte, Bouton, ChampTexte, Dialogue, Niveau, Selection, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::session;

#[component]
pub fn UrgenceEnClasse(eleves: Vec<(Uuid, String)>) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let lieu = RwSignal::new(String::new());
    let eleve = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<Result<String, String>>);
    let envoi = RwSignal::new(false);
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Non précisé".to_string()))
            .chain(eleves.into_iter().map(|(id, nom)| (id.to_string(), nom)))
            .collect();
    let options = StoredValue::new(options);
    let alerter = move |_| {
        let l = lieu.get_untracked().trim().to_string();
        if l.is_empty() {
            resultat.set(Some(Err("Indiquez la salle ou le lieu.".into())));
            return;
        }
        let e = eleve.get_untracked().parse::<Uuid>().ok();
        envoi.set(true);
        spawn_local(async move {
            let r = session::client().sante_urgence_classe(&l, e).await;
            envoi.set(false);
            resultat.set(Some(match r {
                Ok(u) => {
                    let numeros = u
                        .numeros
                        .iter()
                        .map(|(n, t)| format!("{n} : {t}"))
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if u.prevenus == 0 {
                        Err(format!(
                            "Personne n'a pu être prévenu : appelez vous-même. {numeros}"
                        ))
                    } else {
                        Ok(format!("{} personne(s) prévenue(s). {numeros}", u.prevenus))
                    }
                }
                Err(err) => Err(format!(
                    "{} Appelez le 112 et l'accueil.",
                    err.message_utilisateur()
                )),
            }));
        });
    };
    view! {
        <div class="appel-urgence">
            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| { resultat.set(None); ouvert.set(true); })>
                "Urgence en classe"
            </Bouton>
        </div>
        <Dialogue ouvert=ouvert titre="Urgence en classe" id="urgence-classe">
            <div class="dialogue__corps">
                <p>"L'infirmerie et la vie scolaire sont prévenues immédiatement. En cas de danger, appelez d'abord le 15 ou le 112."</p>
                <ChampTexte id="urgence-lieu" libelle="Salle ou lieu" valeur=lieu/>
                <Selection id="urgence-eleve" libelle="Élève concerné (facultatif)" valeur=eleve options=options.get_value()/>
                {move || resultat.get().map(|r| match r {
                    Ok(m) => view! { <Alerte niveau=Niveau::Info titre=m/> }.into_any(),
                    Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
                })}
            </div>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Fermer"</Bouton>
                <Bouton variante=Variante::Danger en_cours=envoi on_click=Callback::new(alerter)>"Prévenir maintenant"</Bouton>
            </div>
        </Dialogue>
    }
}
