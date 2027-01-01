//! Appels faits hors ligne : conflits à trancher (socle 12, lot AS10, AS-134). Une opération reçue après coup n'écrase jamais
//! une ligne que quelqu'un d'autre a changée : elle attend ici que la vie scolaire décide. Le serveur décide des droits
//! (`appel.corriger`) ; appliquer exige un motif et laisse une correction historisée.

use ent_web_api::ConflitHorsLigne;
use ent_web_ui::{Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, Taille, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;

/// « Retard (7 min) », « Localisé : infirmerie », « Absent ».
pub fn libelle_propose(c: &ConflitHorsLigne) -> String {
    let base = match c.etat_propose.as_str() {
        "present" => "Présent",
        "absent" => "Absent",
        "retard" => "En retard",
        "localise" => "Localisé",
        "present_dispense" => "Présent dispensé",
        autre => autre,
    };
    match (c.minutes, c.lieu_code.as_deref()) {
        (Some(m), _) => format!("{base} ({m} min)"),
        (None, Some(l)) => format!("{base} : {l}"),
        _ => base.to_string(),
    }
}

#[component]
pub fn PageConflitsHorsLigne() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        crate::noyau::session::client().conflits_hors_ligne().await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Appels hors ligne : conflits"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Appels hors ligne : conflits".to_string()
            sous_titre="Un geste fait sans réseau n'écrase jamais ce qui a changé entre-temps : décidez ici.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <RefusAcces/>
        <AppareilsRevoques/>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun conflit" message="Tous les appels reçus hors ligne ont été appliqués ou n'avaient rien à changer."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|c| view! { <LigneConflit conflit=c ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// AS0 : des refus d'accès répétés (un appel d'un autre groupe, une suite d'essais) se vérifient avec la personne.
#[component]
fn RefusAcces() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { crate::noyau::session::client().refus_acces_appels().await });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="classe-section" aria-label="Accès refusés répétés">
                <h2 class="vs-section-titre">"Accès à des appels refusés à plusieurs reprises"</h2>
                <ul class="jvs-liste">
                    {l.into_iter().map(|r| view! {
                        <li class="jvs-ligne">{format!("{} : {} refus sur {} appel(s), le {}", r.personne, r.refus, r.appels, r.jour.format("%d/%m/%Y"))}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

/// AS10 : les gestes d'un téléphone perdu ou révoqué se relisent avec la personne.
#[component]
fn AppareilsRevoques() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        crate::noyau::session::client()
            .appels_operations_revoquees()
            .await
    });
    view! {
        {move || liste.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <section class="classe-section" aria-label="Téléphones révoqués">
                <h2 class="vs-section-titre">"Envois d'un téléphone révoqué depuis"</h2>
                <ul class="jvs-liste">
                    {l.into_iter().map(|o| view! {
                        <li class="jvs-ligne">{format!(
                            "{} : {} « {} » ({}) depuis « {} », reçu le {}",
                            o.personne, o.eleve_nom, o.etat, o.resultat, o.appareil, o.recue_le.format("%d/%m/%Y %H:%M")
                        )}</li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[component]
fn LigneConflit(conflit: ConflitHorsLigne, ecriture: Ecriture) -> impl IntoView {
    let id = conflit.operation_id;
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let nom = if conflit.eleve_nom.is_empty() {
        "Élève".to_string()
    } else {
        conflit.eleve_nom.clone()
    };
    let jour = conflit
        .jour
        .map(|j| j.format("%d/%m/%Y").to_string())
        .unwrap_or_default();
    let propose = libelle_propose(&conflit);
    // Un envoi refusé pour une saisie impossible ne s'applique pas : il se vérifie auprès du professeur et s'écarte.
    let applicable = !matches!(
        conflit.raison_code.as_str(),
        "saisie_invalide" | "ligne_inconnue"
    );
    let raison = conflit.raison_libelle.clone();
    let recue = conflit.recue_le.format("%d/%m/%Y %H:%M").to_string();
    let ecarter = move |_| {
        ecriture.lancer(async move {
            crate::noyau::session::client()
                .conflit_hors_ligne_trancher(id, "ecarter", None)
                .await?;
            Ok("Opération écartée : la ligne du serveur reste.".to_string())
        });
    };
    let appliquer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            erreur.set(Some("Indiquez le motif de la correction.".into()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            crate::noyau::session::client()
                .conflit_hors_ligne_trancher(id, "appliquer", Some(m.trim()))
                .await?;
            Ok("Opération appliquée : correction historisée.".to_string())
        });
    };
    view! {
        <li>
            <strong>{nom}</strong> " · appel du " {jour} " : l'appareil dit « " {propose} " »"
            <span class="texte-attenue">{format!(" · {raison} · reçu le {recue}")}</span>
            <form on:submit=appliquer novalidate=true>
                {applicable.then(|| view! {
                    <ChampTexte id=format!("conf-motif-{id}") libelle="Motif (pour appliquer)" valeur=motif/>
                    {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
                    <Bouton variante=Variante::Primaire taille=Taille::Compacte soumettre=true en_cours=ecriture.en_cours>"Appliquer"</Bouton>
                    " "
                })}
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(ecarter)>"Écarter"</Bouton>
            </form>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn conflit(etat: &str, minutes: Option<i32>, lieu: Option<&str>) -> ConflitHorsLigne {
        ConflitHorsLigne {
            operation_id: Uuid::nil(),
            appel_id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            eleve_nom: "Léa".into(),
            jour: None,
            etat_propose: etat.into(),
            minutes,
            lieu_code: lieu.map(String::from),
            raison_code: "ligne_modifiee".into(),
            raison_libelle: "x".into(),
            saisie_appareil_le: Utc::now(),
            recue_le: Utc::now(),
        }
    }

    #[test]
    fn l_etat_propose_est_lisible() {
        assert_eq!(
            libelle_propose(&conflit("retard", Some(7), None)),
            "En retard (7 min)"
        );
        assert_eq!(
            libelle_propose(&conflit("localise", None, Some("infirmerie"))),
            "Localisé : infirmerie"
        );
        assert_eq!(libelle_propose(&conflit("absent", None, None)), "Absent");
    }
}
