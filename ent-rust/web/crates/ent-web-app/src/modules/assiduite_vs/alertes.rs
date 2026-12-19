//! Alertes de suivi (socle 12, lot AS9b) : élèves qui approchent du seuil de signalement, absences non justifiées répétées,
//! retards répétés. Aide à la décision de la vie scolaire : une alerte n'écrit jamais à la famille et ne crée aucun
//! signalement. Routes `/assiduite/alertes-suivi*` d'`ent-api` ; le serveur décide des droits (`assiduite.suivre`).

use ent_web_api::{AlerteSuivi, ISSUES_ALERTE_SUIVI};
use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;

/// Phrase lue par l'écran : « 3 sur 4 ».
pub fn phrase_valeur(a: &AlerteSuivi) -> String {
    match a.nature.as_str() {
        "retards_repetes" => format!("{} retards ce mois-ci (seuil {})", a.valeur, a.seuil),
        "proche_seuil" => format!(
            "{} demi-journées non justifiées sur {} avant signalement",
            a.valeur, a.seuil
        ),
        _ => format!(
            "{} demi-journées non justifiées (seuil {})",
            a.valeur, a.seuil
        ),
    }
}

#[component]
pub fn PageAlertesSuivi() -> impl IntoView {
    // Le jour est posé après l'hydratation : aucune date dans le HTML rendu côté serveur.
    let liste = LocalResource::new(|| async {
        let mois = crate::noyau::temps::aujourdhui();
        let client = crate::noyau::session::client();
        client.alertes_suivi_recalculer(mois).await?;
        client.alertes_suivi(mois, false).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Alertes de suivi"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Alertes de suivi".to_string()
            sous_titre="Élèves à suivre ce mois-ci. Aucun message n'est envoyé à la famille : la vie scolaire décide.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Calcul des alertes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à signaler" message="Aucun élève n'atteint un seuil d'alerte ce mois-ci."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|a| view! { <LigneAlerte alerte=a ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <Alerte niveau=Niveau::Info titre="Comment lire ces alertes">
            <p>"Les seuils sont ceux de la règle d'assiduité de l'établissement. Une alerte disparaît d'elle-même si les faits changent (absence justifiée, retard annulé) ; une alerte traitée garde son issue."</p>
        </Alerte>
    }
}

#[component]
fn LigneAlerte(alerte: AlerteSuivi, ecriture: Ecriture) -> impl IntoView {
    let id = alerte.id;
    let issue = RwSignal::new(ISSUES_ALERTE_SUIVI[0].0.to_string());
    let nom = if alerte.eleve_nom.is_empty() {
        "Élève".to_string()
    } else {
        alerte.eleve_nom.clone()
    };
    let href = format!("{}/eleves/{}", navigation::ASSIDUITE, alerte.eleve_id);
    let phrase = phrase_valeur(&alerte);
    let traitee = alerte.etat == "traitee";
    let issue_libelle = alerte.issue_libelle.clone().unwrap_or_default();
    let options: Vec<(String, String)> = ISSUES_ALERTE_SUIVI
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let traiter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let code = issue.get_untracked();
        ecriture.lancer(async move {
            crate::noyau::session::client()
                .alerte_suivi_traiter(id, &code)
                .await?;
            Ok("Alerte traitée.".to_string())
        });
    };
    view! {
        <li>
            <a href=href><strong>{nom}</strong></a>
            " · " {alerte.libelle.clone()} " : " {phrase}
            {if traitee {
                view! { " " <Badge libelle=format!("Traitée : {issue_libelle}") ton=TonEtat::Ok/> }.into_any()
            } else {
                view! {
                    <form on:submit=traiter novalidate=true>
                        <Selection id=format!("alerte-issue-{id}") libelle="Suite donnée" valeur=issue options=options.clone()/>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte soumettre=true en_cours=ecriture.en_cours>"Marquer traitée"</Bouton>
                    </form>
                }.into_any()
            }}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use uuid::Uuid;

    fn alerte(nature: &str) -> AlerteSuivi {
        AlerteSuivi {
            id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            eleve_nom: "Léa".into(),
            nature: nature.into(),
            libelle: "x".into(),
            mois: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
            valeur: 3,
            seuil: 4,
            etat: "ouverte".into(),
            issue_code: None,
            issue_libelle: None,
        }
    }

    #[test]
    fn les_phrases_disent_la_valeur_et_le_seuil() {
        assert!(
            phrase_valeur(&alerte("proche_seuil")).contains("3")
                && phrase_valeur(&alerte("proche_seuil")).contains("4")
        );
        assert!(phrase_valeur(&alerte("retards_repetes")).contains("retards"));
        assert!(phrase_valeur(&alerte("absences_repetees")).contains("demi-journées"));
    }
}
