//! Dispenses de présence (socle 12, lot AS8, AS-160 à AS-163, AS-167) : décisions de l'établissement, **jamais** une
//! inaptitude médicale (RA-27). La vie scolaire et la direction décident des demandes des familles, posent une dispense
//! pour une matière ou un cours, la terminent. Sans présence requise, l'élève est « attendu ailleurs » à l'appel et jamais
//! compté absent ; avec, il est présent et dispensé de pratique. Le serveur décide des droits (`appel.corriger`).

use chrono::NaiveDate;
use ent_web_api::{CibleDispensePresence, DemandeDispensePresence, DispensePresence};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;

/// Motifs de refus d'une demande (codes du serveur).
pub const REFUS: [(&str, &str); 4] = [
    ("refusee_motif_non_recevable", "Motif non recevable"),
    ("refusee_absences_repetees", "Absences répétées"),
    ("refusee_delai", "Demande trop tardive"),
    ("refusee_autre", "Autre raison"),
];

pub fn libelle_presence(requise: bool) -> &'static str {
    if requise {
        "présent, dispensé de pratique"
    } else {
        "dispensé de venir : jamais compté absent"
    }
}

pub fn periode(debut: NaiveDate, fin: NaiveDate) -> String {
    if debut == fin {
        format!("le {}", debut.format("%d/%m/%Y"))
    } else {
        format!(
            "du {} au {}",
            debut.format("%d/%m/%Y"),
            fin.format("%d/%m/%Y")
        )
    }
}

/// Réponse habituelle à « l'élève reste-t-il en cours ? » : oui, sauf dispense d'au moins `seuil` jours
/// (0 : toujours oui).
pub fn presence_proposee(debut: &str, fin: &str, seuil: i64) -> bool {
    let jour = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    match (jour(debut), jour(fin)) {
        (Some(d), Some(f)) if seuil > 0 => (f - d).num_days() + 1 < seuil,
        _ => true,
    }
}

pub fn libelle_etat(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "active" => ("En cours", TonEtat::Ok),
        "close" => ("Terminée", TonEtat::Neutre),
        _ => ("Annulée", TonEtat::Neutre),
    }
}

#[component]
pub fn PageDispensesPresence() -> impl IntoView {
    let demandes = LocalResource::new(|| async {
        crate::noyau::session::client()
            .demandes_dispense_presence(None)
            .await
    });
    let dispenses = LocalResource::new(|| async {
        crate::noyau::session::client()
            .dispenses_presence(true)
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        demandes.refetch();
        dispenses.refetch();
    }));
    view! {
        <Title text="Dispenses de présence"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Dispenses de présence".to_string()
            sous_titre="Une décision de l'établissement : l'élève n'est pas attendu à un cours, sans que son absence compte.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <Alerte niveau=Niveau::Info titre="Ce n'est pas une inaptitude">
            <p>"Un élève inapte (certificat médical) reste attendu en cours, y compris en EPS. N'écrivez ici aucune information de santé."</p>
        </Alerte>
        <RetourEcriture ecriture=ecriture/>
        <h2 class="vs-section-titre">"Demandes des familles à traiter"</h2>
        {move || match demandes.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let a_traiter: Vec<_> = l.into_iter().filter(|d| d.etat == "en_attente").collect();
                if a_traiter.is_empty() {
                    view! { <EtatVide titre="Aucune demande en attente" message="Les demandes des familles et des élèves majeurs arrivent ici."/> }.into_any()
                } else {
                    view! { <ul class="jvs-liste">{a_traiter.into_iter().map(|d| view! { <LigneDemande demande=d ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
                }
            }
        }}
        <h2 class="vs-section-titre">"Dispenses en cours"</h2>
        {move || match dispenses.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dispenses.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune dispense en cours" message="Posez-en une ci-dessous ou accordez une demande."/> }.into_any(),
            Some(Ok(l)) => view! { <ul class="jvs-liste">{l.into_iter().map(|d| view! { <LigneDispense dispense=d ecriture=ecriture/> }).collect_view()}</ul> }.into_any(),
        }}
        <h2 class="vs-section-titre">"Poser une dispense"</h2>
        <FormulairePose ecriture=ecriture/>
    }
}

#[component]
fn LigneDemande(demande: DemandeDispensePresence, ecriture: Ecriture) -> impl IntoView {
    let id = demande.id;
    let code = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let nom = demande.eleve_nom.clone().unwrap_or_else(|| "Élève".into());
    let cible = demande.cible.clone().unwrap_or_else(|| "cours".into());
    let intitule = demande
        .intitule
        .clone()
        .map(|i| format!(" · « {i} »"))
        .unwrap_or_default();
    let accorder = move |requise: bool| {
        ecriture.lancer(async move {
            crate::noyau::session::client()
                .dispense_presence_decider(id, "accordee", Some(requise), None)
                .await?;
            Ok("Dispense accordée.".to_string())
        });
    };
    let refuser = move |_| {
        let c = code.get_untracked();
        if c.is_empty() {
            erreur.set(Some("Choisissez la raison du refus.".into()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            crate::noyau::session::client()
                .dispense_presence_decider(id, "refusee", None, Some(&c))
                .await?;
            Ok("Demande refusée.".to_string())
        });
    };
    let options: Vec<(String, String)> =
        std::iter::once((String::new(), "Raison du refus…".to_string()))
            .chain(REFUS.iter().map(|(c, l)| (c.to_string(), l.to_string())))
            .collect();
    view! {
        <li>
            <strong>{nom}</strong> " : " {cible} " " {periode(demande.debut, demande.fin)} {intitule}
            <div>
                <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| accorder(false))>"Accorder : dispensé de venir"</Bouton>
                " "
                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| accorder(true))>"Accorder : présent, dispensé de pratique"</Bouton>
            </div>
            <Selection id=format!("disp-refus-{id}") libelle="Refuser pour" valeur=code options=options/>
            {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(refuser)>"Refuser"</Bouton>
        </li>
    }
}

#[component]
fn LigneDispense(dispense: DispensePresence, ecriture: Ecriture) -> impl IntoView {
    let id = dispense.id;
    let nom = dispense.eleve_nom.clone().unwrap_or_else(|| "Élève".into());
    let cible = dispense.cible.clone().unwrap_or_default();
    let (etat, ton) = libelle_etat(&dispense.etat);
    let origine = if dispense.origine == "demande" {
        "à la demande de la famille"
    } else {
        "décidée par l'établissement"
    };
    let terminer = move |_| {
        ecriture.lancer(async move {
            crate::noyau::session::client()
                .dispense_presence_terminer(id, None)
                .await?;
            Ok("Dispense terminée.".to_string())
        });
    };
    view! {
        <li>
            <strong>{nom}</strong> " : " {cible} " " {periode(dispense.debut, dispense.fin)} " · " {libelle_presence(dispense.presence_requise)}
            " " <Badge libelle=etat.to_string() ton=ton/>
            <span class="texte-attenue">{format!(" · {origine}")}</span>
            <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(terminer)>"Terminer aujourd'hui"</Bouton>
        </li>
    }
}

#[component]
fn FormulairePose(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let cibles = RwSignal::new(Vec::<CibleDispensePresence>::new());
    let cible = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let requise = RwSignal::new(true);
    // La réponse habituelle de l'établissement remplit la case tant que la personne n'y a pas touché.
    let habitude =
        LocalResource::new(|| async { crate::noyau::session::client().dispense_habitude().await });
    let proposee = StoredValue::new(true);
    Effect::new(move |_| {
        let seuil = habitude.get().and_then(Result::ok).unwrap_or(0);
        let proposition = presence_proposee(&debut.get(), &fin.get(), seuil);
        if requise.get_untracked() == proposee.get_value() {
            requise.set(proposition);
        }
        proposee.set_value(proposition);
    });
    let intitule = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let choisir = Callback::new(move |e: (Uuid, String)| {
        let id = e.0;
        eleve.set(Some(e));
        cible.set(String::new());
        leptos::task::spawn_local(async move {
            match crate::noyau::session::client().dispenses_cibles(id).await {
                Ok(l) => cibles.set(l),
                Err(_) => {
                    cibles.set(Vec::new());
                    erreur.set(Some("Impossible de lire les cours de cet élève.".into()));
                }
            }
        });
    });
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((id, _)) = eleve.get_untracked() else {
            ecriture.manque("Choisissez un élève.");
            return;
        };
        let choisie = cibles
            .get_untracked()
            .into_iter()
            .find(|c| format!("{}:{}", c.portee, c.id) == cible.get_untracked());
        let (d, f) = (
            NaiveDate::parse_from_str(&debut.get_untracked(), "%Y-%m-%d"),
            NaiveDate::parse_from_str(&fin.get_untracked(), "%Y-%m-%d"),
        );
        let (Some(c), Ok(d), Ok(f)) = (choisie, d, f) else {
            erreur.set(Some(
                "Choisissez la matière ou le cours et les deux dates.".into(),
            ));
            return;
        };
        erreur.set(None);
        let r = requise.get_untracked();
        let i = intitule.get_untracked();
        ecriture.lancer(async move {
            let i = i.trim().to_string();
            crate::noyau::session::client()
                .dispense_presence_poser(id, &c, d, f, r, (!i.is_empty()).then_some(i.as_str()))
                .await?;
            Ok("Dispense posée.".to_string())
        });
    };
    view! {
        {move || match eleve.get() {
            None => view! {
                <RechercheEleve id="disp-eleve-q" libelle="Élève (nom, prénom ou classe)" action="Dispenser" on_choisir=choisir/>
            }.into_any(),
            Some((_, nom)) => {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Matière ou cours…".to_string()))
                    .chain(cibles.get().into_iter().map(|c| (format!("{}:{}", c.portee, c.id), c.libelle)))
                    .collect();
                view! {
                    <form on:submit=soumettre novalidate=true>
                        <p><strong>{nom}</strong> " " <a href="#" on:click=move |ev| { ev.prevent_default(); eleve.set(None); }>"Changer d'élève"</a></p>
                        <Selection id="disp-cible" libelle="Dispensé de" valeur=cible options=options/>
                        <ChampTexte id="disp-debut" libelle="À partir du" valeur=debut genre="date" requis=true/>
                        <ChampTexte id="disp-fin" libelle="Jusqu'au (au plus la fin de l'année)" valeur=fin genre="date" requis=true/>
                        <Case id="disp-requise" libelle="L'élève reste présent en cours (dispensé de pratique)" coche=requise/>
                        <ChampTexte id="disp-intitule" libelle="Libellé neutre (facultatif, ex. « Piscine du jeudi »)" valeur=intitule/>
                        {move || erreur.get().map(|e| view! { <p role="alert">{e}</p> })}
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Poser la dispense"</Bouton>
                    </form>
                }.into_any()
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_textes_distinguent_les_deux_dispenses() {
        assert!(libelle_presence(false).contains("jamais compté absent"));
        assert!(libelle_presence(true).contains("dispensé de pratique"));
    }

    #[test]
    fn la_periode_se_lit() {
        let a = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        let b = NaiveDate::from_ymd_opt(2027, 1, 8).unwrap();
        assert_eq!(periode(a, a), "le 14/12/2026");
        assert_eq!(periode(a, b), "du 14/12/2026 au 08/01/2027");
    }

    #[test]
    fn chaque_refus_a_un_code_de_refus() {
        assert!(REFUS.iter().all(|(c, _)| c.starts_with("refusee_")));
    }
}

#[cfg(test)]
mod tests_habitude {
    use super::*;

    #[test]
    fn la_presence_est_proposee_sauf_longue_dispense() {
        assert!(presence_proposee("2026-09-01", "2026-09-30", 0));
        assert!(presence_proposee("2026-09-01", "2026-09-13", 14));
        assert!(!presence_proposee("2026-09-01", "2026-09-14", 14));
        assert!(presence_proposee("", "2026-09-14", 14));
    }
}
