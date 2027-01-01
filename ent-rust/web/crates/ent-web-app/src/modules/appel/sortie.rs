//! Depuis l'appel (socle 13, DIS-148 et DIS-325) : exclure un élève du cours (travail obligatoire, ligne « vie
//! scolaire ») et appeler la vie scolaire quand le cours ne peut plus continuer. Le serveur juge les droits.

use ent_web_ui::{Alerte, Bouton, ChampTexte, Dialogue, Niveau, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::noyau::session;

#[component]
pub fn SortieDeCours(
    appel_id: Uuid,
    eleves: Vec<(Uuid, String)>,
    on_fait: Callback<()>,
) -> impl IntoView {
    let exclure = RwSignal::new(false);
    let appeler = RwSignal::new(false);
    let eleve = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let travail = RwSignal::new(String::new());
    let accompagne = RwSignal::new("seul".to_string());
    let lieu = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<Result<String, String>>);
    let envoi = RwSignal::new(false);
    // La feuille n'est relue qu'à la fermeture de la fenêtre : la relire tout de suite recrée ce bloc et efface le
    // message qui confirme l'exclusion au professeur.
    let a_relire = RwSignal::new(false);
    Effect::new(move |_| {
        if !exclure.get() && a_relire.get_untracked() {
            a_relire.set(false);
            on_fait.run(());
        }
    });
    let noms: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir un élève".to_string()))
            .chain(eleves.into_iter().map(|(id, nom)| (id.to_string(), nom)))
            .collect();
    let noms = StoredValue::new(noms);
    let accompagnements: Vec<(String, String)> = [
        ("seul", "Seul"),
        ("delegue", "Accompagné d'un délégué"),
        ("adulte", "Accompagné d'un adulte"),
    ]
    .iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect();
    let accompagnements = StoredValue::new(accompagnements);

    let valider = move |_| {
        let Ok(e) = eleve.get_untracked().parse::<Uuid>() else {
            resultat.set(Some(Err("Choisissez un élève.".into())));
            return;
        };
        let (m, t) = (
            motif.get_untracked().trim().to_string(),
            travail.get_untracked().trim().to_string(),
        );
        if m.is_empty() || t.is_empty() {
            resultat.set(Some(Err(
                "Le motif et le travail à faire sont obligatoires.".into(),
            )));
            return;
        }
        let a = accompagne.get_untracked();
        envoi.set(true);
        spawn_local(async move {
            let r = session::client()
                .discipline_exclure_du_cours(appel_id, e, &m, &t, &a)
                .await;
            envoi.set(false);
            match r {
                Ok(p) => {
                    resultat.set(Some(Ok(format!(
                        "Élève exclu du cours ({}). La vie scolaire attend son arrivée.",
                        p.numero
                    ))));
                    motif.set(String::new());
                    travail.set(String::new());
                    a_relire.set(true);
                }
                Err(err) => resultat.set(Some(Err(format!(
                    "{} Exclusion non transmise : appelez la vie scolaire.",
                    err.message_utilisateur()
                )))),
            }
        });
    };
    let prevenir = move |_| {
        let l = lieu.get_untracked().trim().to_string();
        if l.is_empty() {
            resultat.set(Some(Err("Indiquez la salle ou le lieu.".into())));
            return;
        }
        let e = eleve.get_untracked().parse::<Uuid>().ok();
        envoi.set(true);
        spawn_local(async move {
            let r = session::client()
                .discipline_appeler_vie_scolaire(appel_id, e, &l)
                .await;
            envoi.set(false);
            resultat.set(Some(match r {
                Ok(0) => Err("Personne n'a pu être prévenu : appelez vous-même.".into()),
                Ok(n) => Ok(format!("{n} personne(s) prévenue(s).")),
                Err(err) => Err(format!(
                    "{} Appelez la vie scolaire.",
                    err.message_utilisateur()
                )),
            }));
        });
    };
    let retour = move || {
        resultat.get().map(|r| match r {
            Ok(m) => view! { <Alerte niveau=Niveau::Info titre=m/> }.into_any(),
            Err(m) => view! { <Alerte niveau=Niveau::Erreur titre=m/> }.into_any(),
        })
    };
    view! {
        <div class="appel-urgence">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { resultat.set(None); exclure.set(true); })>
                "Exclure du cours"
            </Bouton>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| { resultat.set(None); appeler.set(true); })>
                "Appeler la vie scolaire"
            </Bouton>
        </div>
        <Dialogue ouvert=exclure titre="Exclure du cours" id="exclusion-cours">
            <div class="dialogue__corps">
                <Selection id="exclusion-eleve" libelle="Élève" valeur=eleve options=noms.get_value()/>
                <ZoneTexte id="exclusion-motif" libelle="Motif (lu par la famille)" valeur=motif/>
                <ZoneTexte id="exclusion-travail" libelle="Travail à faire" valeur=travail/>
                <Selection id="exclusion-accompagne" libelle="Il rejoint la vie scolaire" valeur=accompagne options=accompagnements.get_value()/>
                {retour}
            </div>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| exclure.set(false))>"Fermer"</Bouton>
                <Bouton variante=Variante::Danger en_cours=envoi on_click=Callback::new(valider)>"Exclure"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=appeler titre="Appeler la vie scolaire" id="appel-vie-scolaire">
            <div class="dialogue__corps">
                <ChampTexte id="appel-vs-lieu" libelle="Salle ou lieu" valeur=lieu/>
                <Selection id="appel-vs-eleve" libelle="Élève concerné (facultatif)" valeur=eleve options=noms.get_value()/>
                {retour}
            </div>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| appeler.set(false))>"Fermer"</Bouton>
                <Bouton en_cours=envoi on_click=Callback::new(prevenir)>"Prévenir"</Bouton>
            </div>
        </Dialogue>
    }
}
