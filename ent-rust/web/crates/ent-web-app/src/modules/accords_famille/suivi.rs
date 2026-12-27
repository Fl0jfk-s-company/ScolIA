//! Secrétariat et direction : « qui a consenti » (`/web/autorisations/suivi`). Une classe, un accord, un usage ; puis,
//! par élève, la réponse de chaque responsable et la saisie d'une réponse reçue sur papier ou au guichet.
//!
//! Aucune règle ici : droits, qualité du décideur, dates et preuve exigée sont ceux du serveur.

use ent_web_api::{ApiError, DecideurSuiviDto, SaisieAgentCorps, SuiviEleveDto, UsageSuiviDto};
use ent_web_ui::{
    AccesRefuse, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris};

pub fn libelle_verdict(v: &str) -> &'static str {
    match v {
        "autorise" => "Autorisé",
        "refuse" => "Refusé",
        "en_attente" => "En attente",
        "desaccord" => "Désaccord",
        "expire" => "Expiré",
        "a_renouveler" => "À renouveler",
        "protege" => "Protégé",
        "non_requis" => "Non requis",
        _ => "Inconnu",
    }
}

fn ton_verdict(v: &str) -> TonEtat {
    match v {
        "autorise" | "non_requis" => TonEtat::Ok,
        "refuse" | "desaccord" | "protege" => TonEtat::Mal,
        _ => TonEtat::Avertissement,
    }
}

pub fn libelle_canal(c: &str) -> &'static str {
    match c {
        "papier" => "papier",
        "guichet" => "au guichet",
        "passkey" | "code" => "signature électronique",
        "reprise_dossier" | "reprise_sans_preuve" | "attestation_reprise" => "reprise de dossier",
        _ => "en ligne",
    }
}

/// Réponses saisies : chaque ligne doit être « oui » ou « non » (jamais d'accord par défaut) ; un papier porte sa date.
pub type Saisie = (Option<String>, Vec<(String, bool)>);

pub fn composer_saisie(
    canal: &str,
    date: &str,
    codes: &[String],
    choix: &[String],
) -> Result<Saisie, &'static str> {
    let date = match canal {
        "papier" if date.trim().is_empty() => return Err("Indiquez la date portée sur le papier."),
        "papier" => Some(date.trim().to_string()),
        "guichet" => None,
        _ => return Err("Choisissez papier ou guichet."),
    };
    if codes.is_empty() || codes.len() != choix.len() {
        return Err("Répondez à chaque ligne.");
    }
    let usages = codes
        .iter()
        .zip(choix)
        .map(|(code, c)| match c.as_str() {
            "oui" => Ok((code.clone(), true)),
            "non" => Ok((code.clone(), false)),
            _ => Err("Répondez à chaque ligne."),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((date, usages))
}

#[component]
pub fn PageSuiviAutorisations() -> impl IntoView {
    let objets =
        LocalResource::new(|| async { session::client().accords_objets_etablissement().await });
    let classes = LocalResource::new(|| async { session::client().classes(aujourdhui()).await });
    let objet = RwSignal::new(String::new());
    let usage = RwSignal::new(String::new());
    let classe = RwSignal::new(String::new());
    let eleve = RwSignal::new(None::<Uuid>);
    let usages = LocalResource::new(move || {
        let code = objet.get();
        async move {
            if code.is_empty() {
                Ok(Vec::new())
            } else {
                session::client().accords_usages_objet(&code).await
            }
        }
    });
    let grille = LocalResource::new(move || {
        let (o, u, c) = (objet.get(), usage.get(), classe.get());
        async move {
            match c.parse::<Uuid>() {
                Ok(c) if !o.is_empty() && !u.is_empty() => session::client()
                    .accords_grille_classe(c, &o, &u)
                    .await
                    .map(Some),
                _ => Ok(None),
            }
        }
    });
    // Changer d'accord remet l'usage et le détail à zéro.
    Effect::new(move |_| {
        objet.track();
        usage.set(String::new());
        eleve.set(None);
    });
    view! {
        <Title text="Suivi des autorisations"/>
        <EnTetePage titre="Suivi des autorisations".to_string()
            sous_titre="Qui a consenti, à quoi, et ce qui manque. Chaque consultation est enregistrée.".to_string()/>
        {move || match objets.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet écran est réservé au secrétariat et à la direction."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| objets.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir une autorisation".to_string())];
                options.extend(
                    l.into_iter()
                        .filter(|o| o.actif && o.sujet_type == "eleve")
                        .map(|o| (o.code, o.libelle)),
                );
                view! { <Selection id="suivi-objet" libelle="Autorisation" valeur=objet options=options/> }.into_any()
            }
        }}
        {move || match usages.get() {
            Some(Ok(l)) if !l.is_empty() => {
                let mut options = vec![(String::new(), "Choisir un usage".to_string())];
                options.extend(l.into_iter().filter(|u| !u.mission).map(|u| (u.code, u.libelle)));
                view! { <Selection id="suivi-usage" libelle="Usage" valeur=usage options=options/> }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| usages.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
        {move || match classes.get() {
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir une classe".to_string())];
                options.extend(l.iter().map(|c| (c.id.to_string(), c.libelle.clone())));
                view! { <Selection id="suivi-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
            }
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
            None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
        }}
        {move || match grille.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la classe…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| grille.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Aucun élève" message="Aucun élève visible dans cette classe."/> }.into_any(),
            Some(Ok(Some(l))) => {
                let autorises = l.iter().filter(|e| e.verdict == "autorise").count();
                let total = l.len();
                view! {
                    <p>{format!("{autorises} autorisé(s) sur {total} élève(s).")}</p>
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| {
                            let id = e.eleve_id;
                            let nom = format!("{} {}", e.nom, e.prenom);
                            view! {
                                <li class="jvs-ligne">
                                    <strong>{nom.clone()}</strong>
                                    <Badge libelle=libelle_verdict(&e.verdict) ton=ton_verdict(&e.verdict)/>
                                    <Bouton variante=Variante::Secondaire libelle_accessible=format!("Détail : {nom}")
                                        on_click=Callback::new(move |_| eleve.set(Some(id)))>"Détail"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        {move || eleve.get().map(|id| view! {
            <Detail objet=objet.get_untracked() eleve_id=id apres=Callback::new(move |_| grille.refetch())/>
        })}
    }
}

#[component]
fn Detail(objet: String, eleve_id: Uuid, apres: Callback<()>) -> impl IntoView {
    let code = objet.clone();
    let detail = LocalResource::new(move || {
        let code = code.clone();
        async move { session::client().accords_suivi_eleve(&code, eleve_id).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        detail.refetch();
        apres.run(());
    }));
    view! {
        <section class="ra-section" aria-label="Détail de l'élève">
            <RetourEcriture ecriture=ecriture/>
            {move || match detail.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du détail…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(s)) => view! { <Fiche objet=objet.clone() s=s ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Fiche(objet: String, s: SuiviEleveDto, ecriture: Ecriture) -> impl IntoView {
    let SuiviEleveDto {
        eleve_id,
        eleve_nom,
        eleve_prenom,
        decide_seul,
        version,
        saisie_possible,
        usages,
        decideurs,
    } = s;
    view! {
        <h2 class="vs-section-titre">{format!("{eleve_nom} {eleve_prenom}")}</h2>
        {decide_seul.then(|| view! { <p class="texte-attenue">"Cet élève décide seul."</p> })}
        <ul class="jvs-liste">
            {usages.iter().map(|u| view! {
                <li class="jvs-ligne">
                    <span>{u.libelle.clone()}</span>
                    <Badge libelle=libelle_verdict(&u.verdict) ton=ton_verdict(&u.verdict)/>
                </li>
            }).collect_view()}
        </ul>
        {decideurs.is_empty().then(|| view! { <p class="texte-attenue">"Aucun responsable ne peut décider : vérifiez les liens de la famille."</p> })}
        {decideurs.into_iter().enumerate().map(|(rang, d)| view! {
            <Decideur
                rang=rang
                objet=objet.clone()
                eleve_id=eleve_id
                version=version
                saisie_possible=saisie_possible
                usages=usages.clone()
                d=d
                ecriture=ecriture
            />
        }).collect_view()}
    }
}

#[component]
fn Decideur(
    rang: usize,
    objet: String,
    eleve_id: Uuid,
    version: Option<i32>,
    saisie_possible: bool,
    usages: Vec<UsageSuiviDto>,
    d: DecideurSuiviDto,
    ecriture: Ecriture,
) -> impl IntoView {
    let nom = format!("{} {}", d.nom, d.prenom);
    let lignes = usages
        .iter()
        .map(|u| {
            let texte = d
                .decisions
                .iter()
                .find(|x| x.usage_code == u.code)
                .map_or_else(
                    || format!("{} : pas de réponse", u.libelle),
                    |x| {
                        format!(
                            "{} : {} ({}, {})",
                            u.libelle,
                            if x.accorde { "autorise" } else { "refuse" },
                            libelle_canal(&x.canal),
                            date_heure_paris(x.decide_le)
                        )
                    },
                );
            view! { <li>{texte}</li> }
        })
        .collect_view();
    let ouvrir = RwSignal::new(false);
    let saisie = match (d.user_id, version) {
        (Some(user_id), Some(v)) if saisie_possible => Some((user_id, v)),
        _ => None,
    };
    let sans_compte = d.user_id.is_none();
    view! {
        <article class="pile carte">
            <h3>{nom.clone()}</h3>
            <ul>{lignes}</ul>
            {sans_compte.then(|| view! { <p class="texte-attenue">"Sans compte : sa réponse ne peut pas encore être saisie."</p> })}
            {saisie.map(|(user_id, v)| view! {
                <Bouton variante=Variante::Secondaire libelle_accessible=format!("Saisir la réponse de {nom}")
                    on_click=Callback::new(move |_| ouvrir.update(|o| *o = !*o))>"Saisir une réponse papier ou guichet"</Bouton>
                {
                    let (objet, usages, nom) = (objet.clone(), usages.clone(), nom.clone());
                    move || ouvrir.get().then(|| view! {
                        <FormSaisie prefixe=format!("saisie-{rang}") objet=objet.clone() eleve_id=eleve_id
                            user_id=user_id version=v usages=usages.clone() nom=nom.clone() ecriture=ecriture/>
                    })
                }
            })}
        </article>
    }
}

#[component]
fn FormSaisie(
    prefixe: String,
    objet: String,
    eleve_id: Uuid,
    user_id: Uuid,
    version: i32,
    usages: Vec<UsageSuiviDto>,
    nom: String,
    ecriture: Ecriture,
) -> impl IntoView {
    let canal = RwSignal::new("papier".to_string());
    let date = RwSignal::new(String::new());
    let choix: Vec<RwSignal<String>> = usages
        .iter()
        .map(|_| RwSignal::new(String::new()))
        .collect();
    let codes: Vec<String> = usages.iter().map(|u| u.code.clone()).collect();
    let erreur = RwSignal::new(None::<&'static str>);
    let confirmer = RwSignal::new(false);
    let composer = {
        let (codes, choix) = (codes.clone(), choix.clone());
        move || {
            let lus: Vec<String> = choix.iter().map(|c| c.get_untracked()).collect();
            composer_saisie(&canal.get_untracked(), &date.get_untracked(), &codes, &lus)
        }
    };
    let verifier = {
        let composer = composer.clone();
        move |_| match composer() {
            Ok(_) => {
                erreur.set(None);
                confirmer.set(true);
            }
            Err(m) => erreur.set(Some(m)),
        }
    };
    let envoyer = Callback::new(move |_| {
        let Ok((date_signature, usages)) = composer() else {
            return;
        };
        let corps = SaisieAgentCorps {
            objet_code: objet.clone(),
            eleve_id,
            decideur_user_id: user_id,
            canal: canal.get_untracked(),
            date_signature,
            version_vue: version,
            usages,
        };
        ecriture.lancer(async move {
            session::client().accords_saisir(&corps).await?;
            Ok("Réponse enregistrée.".to_string())
        });
    });
    let champs = usages
        .iter()
        .zip(choix.clone())
        .enumerate()
        .map(|(i, (u, valeur))| {
            let options = vec![
                (String::new(), "Choisir…".to_string()),
                ("oui".to_string(), "Autorise".to_string()),
                ("non".to_string(), "Refuse".to_string()),
            ];
            view! { <Selection id=format!("{prefixe}-u{i}") libelle=u.libelle.clone() valeur=valeur options=options requis=true/> }
        })
        .collect_view();
    view! {
        <div class="pile">
            <Selection id=format!("{prefixe}-canal") libelle="Reçue" valeur=canal
                options=vec![("papier".to_string(), "Sur un papier signé".to_string()), ("guichet".to_string(), "Au guichet".to_string())]/>
            {
                let id = format!("{prefixe}-date");
                move || (canal.get() == "papier").then(|| view! {
                    <ChampTexte id=id.clone() libelle="Date portée sur le papier" genre="date" valeur=date requis=true/>
                })
            }
            {champs}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(verifier)>"Enregistrer la réponse"</Bouton>
            <Confirmation ouvert=confirmer id=format!("{prefixe}-confirmer") titre="Enregistrer au nom de ce responsable ?"
                message=format!("La réponse de {nom} sera enregistrée, avec votre nom comme agent de saisie. Elle ne pourra pas être effacée.")
                libelle_confirmer="Enregistrer" libelle_annuler="Relire" on_confirmer=envoyer/>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_complete_et_datee() {
        let codes = vec!["a".to_string(), "b".to_string()];
        let oui_non = vec!["oui".to_string(), "non".to_string()];
        assert_eq!(
            composer_saisie("papier", " 2026-09-02 ", &codes, &oui_non),
            Ok((
                Some("2026-09-02".to_string()),
                vec![("a".to_string(), true), ("b".to_string(), false)]
            ))
        );
        assert!(composer_saisie("papier", "", &codes, &oui_non).is_err());
        assert_eq!(
            composer_saisie("guichet", "2026-09-02", &codes, &oui_non).map(|r| r.0),
            Ok(None)
        );
        let trou = vec!["oui".to_string(), String::new()];
        assert!(composer_saisie("guichet", "", &codes, &trou).is_err());
        assert!(composer_saisie("", "", &codes, &oui_non).is_err());
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_verdict("a_renouveler"), "À renouveler");
        assert_eq!(libelle_verdict("???"), "Inconnu");
        assert_eq!(libelle_canal("papier"), "papier");
        assert_eq!(libelle_canal("en_ligne"), "en ligne");
    }
}
