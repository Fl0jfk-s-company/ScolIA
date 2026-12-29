//! `/web/maitre-apprentissage/{jeton}` : page **publique** du maître d'apprentissage (socle 51, lots PBA9 et PBA11),
//! sans compte. Il y lit les semaines validées d'assiduité de son apprenti, confirme les visites, signe les entretiens
//! et complète le livret. Le jeton de son lien fait foi ; le serveur juge tout et ne dit rien d'un lien refusé.

use chrono::{DateTime, NaiveDate, Utc};
use ent_web_api::{
    AccueilMaitreApi, ApiError, LigneLivretMaitreApi, SaisieLivretMaitre, SemaineMaitreApi,
};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, Niveau, Selection, Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::modules::apprentissage_suivi::{date_saisie, niveau_saisi};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, aujourdhui, date_complete};

const NOUVELLE: &str = "";

/// « mardi 1er septembre 2026 » : un contrat court sur deux ou trois années civiles, l'année est toujours écrite.
pub fn date_avec_annee(d: NaiveDate) -> String {
    date_complete(d).to_lowercase()
}

/// Date et heure de Paris, année comprise : « mardi 12 janvier 2027, 10:00 ».
fn date_heure_avec_annee(utc: DateTime<Utc>) -> String {
    let local = a_paris(utc);
    format!(
        "{}, {}",
        date_avec_annee(local.date()),
        local.format("%H:%M")
    )
}

/// Temps manqué lisible : « 3 h 30 », « 45 min ».
pub fn duree_manquee(minutes: i32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m:02}"),
    }
}

/// Code interne d'une compétence saisie librement : le maître ne tape qu'un intitulé.
pub fn code_de(libelle: &str) -> String {
    let code: String = libelle
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    code.trim_matches('-').to_string()
}

/// Compétences déjà au livret, une fois chacune : (code, intitulé).
pub fn competences(lignes: &[LigneLivretMaitreApi]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for l in lignes {
        if !v.iter().any(|(c, _)| *c == l.element_code) {
            v.push((l.element_code.clone(), l.element_libelle.clone()));
        }
    }
    v
}

#[component]
pub fn PageMaitreApprentissage() -> impl IntoView {
    let params = use_params_map();
    let jeton = StoredValue::new(params.read_untracked().get("jeton").unwrap_or_default());
    let accueil = LocalResource::new(move || async move {
        session::client_public()
            .maitre_accueil(&jeton.get_value())
            .await
    });
    view! {
        <Title text="Suivi de votre apprenti"/>
        <main class="stg-lien">
            <h1>"Votre apprenti"</h1>
            {move || match accueil.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Introuvable(_))) => view! {
                    <p>"Ce lien n'est pas valable ou a expiré. Demandez à l'établissement de vous en envoyer un nouveau."</p>
                }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accueil.refetch())/>
                }.into_any(),
                Some(Ok(a)) => view! { <Suivi a=a jeton=jeton/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Suivi(a: AccueilMaitreApi, jeton: StoredValue<String>) -> impl IntoView {
    view! {
        <p>{a.etablissement}</p>
        <p>{format!("{}, en contrat du {} au {}.", a.apprenti, date_avec_annee(a.debut), date_avec_annee(a.fin))}</p>
        <Assiduite jeton=jeton/>
        <InformationsCentre jeton=jeton/>
        <Visites jeton=jeton/>
        <Entretiens jeton=jeton/>
        <Livret jeton=jeton/>
    }
}

fn semaine(s: SemaineMaitreApi) -> impl IntoView {
    let titre = format!(
        "Semaine du {} au {}",
        date_avec_annee(s.du),
        date_avec_annee(s.au)
    );
    let contenu = if s.lignes.is_empty() {
        view! { <p>"Aucune absence en centre."</p> }.into_any()
    } else {
        view! {
            <ul class="stg-liste">
                {s.lignes.into_iter().map(|l| view! {
                    <li>{format!(
                        "{}, {} : {} manquées, {}",
                        date_avec_annee(l.jour),
                        if l.periode == "apres_midi" { "après-midi" } else { "matin" },
                        duree_manquee(l.minutes_manquees),
                        if l.justifiee { "justifié" } else { "non justifié" },
                    )}</li>
                }).collect_view()}
            </ul>
        }
        .into_any()
    };
    view! { <h3>{titre}</h3> {contenu} }
}

#[component]
fn Assiduite(jeton: StoredValue<String>) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client_public()
            .maitre_assiduite(&jeton.get_value())
            .await
    });
    view! {
        <section class="stg-groupe" aria-labelledby="ma-t-assiduite">
            <h2 id="ma-t-assiduite">"Assiduité en centre de formation"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(mut v)) if !v.is_empty() => {
                    v.sort_by_key(|s| std::cmp::Reverse(s.du));
                    v.into_iter().map(semaine).collect_view().into_any()
                }
                Some(Ok(_)) => view! { <p>"Aucune semaine n'a encore été validée par le centre."</p> }.into_any(),
            }}
        </section>
    }
}

/// PBA-176, 181, 182 : exclusions et fermetures du centre ; attestation d'une absence à la demande de l'employeur.
#[component]
fn InformationsCentre(jeton: StoredValue<String>) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client_public()
            .maitre_informations(&jeton.get_value())
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let (du, au, texte) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section class="stg-groupe" aria-labelledby="ma-t-centre">
            <h2 id="ma-t-centre">"Informations du centre"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! { <p>"Aucune information."</p> }.into_any(),
                Some(Ok(v)) => view! {
                    <ul class="stg-liste">
                        {v.into_iter().map(|i| view! {
                            <li>{format!("{} du {} au {}{}",
                                if i.nature == "fermeture" { "Fermeture du centre (heures non imputées à l'apprenti)" } else { "Absence du centre (exclusion temporaire)" },
                                date_avec_annee(i.du), date_avec_annee(i.au),
                                i.motif.map(|m| format!(" : {m}")).unwrap_or_default())}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Attester une absence à votre demande"</h3>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="ma-att-du" libelle="Du" valeur=du aide="AAAA-MM-JJ"/>
            <ChampTexte id="ma-att-au" libelle="Au" valeur=au aide="AAAA-MM-JJ"/>
            <ZoneTexte id="ma-att-txt" libelle="Objet (sans donnée de santé)" valeur=texte/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match (date_saisie(&du.get_untracked()), date_saisie(&au.get_untracked())) {
                    (Ok(d), Ok(a)) => {
                        erreur.set(None);
                        let t = texte.get_untracked();
                        ecriture.lancer(async move {
                            session::client_public().maitre_attester(&jeton.get_value(), d, a, &t).await?;
                            Ok("Attestation transmise au centre.".to_string())
                        });
                    }
                    (Err(e), _) | (_, Err(e)) => erreur.set(Some(e)),
                }
            })>"Envoyer l'attestation"</Bouton>
        </section>
    }
}

#[component]
fn Visites(jeton: StoredValue<String>) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client_public()
            .maitre_visites(&jeton.get_value())
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section class="stg-groupe" aria-labelledby="ma-t-visites">
            <h2 id="ma-t-visites">"Visites du formateur"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! { <p>"Aucune visite prévue."</p> }.into_any(),
                Some(Ok(v)) => view! {
                    <ul class="stg-liste">
                        {v.into_iter().map(|x| {
                            let id: Uuid = x.id;
                            let lieu = x.lieu.map(|l| format!(", {l}")).unwrap_or_default();
                            let suite = match x.etat.as_str() {
                                "planifiee" => view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client_public().maitre_confirmer_visite(&jeton.get_value(), id).await?;
                                            Ok("Visite confirmée.".to_string())
                                        });
                                    })>"Confirmer"</Bouton>
                                }.into_any(),
                                "confirmee" => view! { <span>" Confirmée."</span> }.into_any(),
                                _ => view! { <span>" Réalisée."</span> }.into_any(),
                            };
                            view! { <li>{format!("{}{lieu}", date_heure_avec_annee(x.prevue_le))} {suite}</li> }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Entretiens(jeton: StoredValue<String>) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client_public()
            .maitre_entretiens(&jeton.get_value())
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let a_signer = RwSignal::new(None::<Uuid>);
    let confirmer = RwSignal::new(false);
    let signer = Callback::new(move |_| {
        let Some(id) = a_signer.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client_public()
                .maitre_signer_entretien(&jeton.get_value(), id)
                .await?;
            Ok("Compte rendu signé.".to_string())
        });
    });
    view! {
        <section class="stg-groupe" aria-labelledby="ma-t-entretiens">
            <h2 id="ma-t-entretiens">"Entretiens à trois"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Confirmation ouvert=confirmer id="ma-signer" titre="Signer ce compte rendu ?"
                message="Votre signature est datée et ne peut pas être retirée d'ici."
                libelle_confirmer="Signer" on_confirmer=signer/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) if v.is_empty() => view! { <p>"Aucun compte rendu d'entretien pour le moment."</p> }.into_any(),
                Some(Ok(v)) => v.into_iter().map(|e| {
                    let id: Uuid = e.id;
                    let signature = match e.signe_maitre_le {
                        Some(q) => view! { <p>{format!("Vous avez signé le {}.", date_heure_avec_annee(q))}</p> }.into_any(),
                        None => view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                a_signer.set(Some(id));
                                confirmer.set(true);
                            })>"Signer ce compte rendu"</Bouton>
                        }.into_any(),
                    };
                    view! {
                        <h3>{format!("Entretien du {}", date_avec_annee(e.tenu_le))}</h3>
                        <p class="dis-texte">{e.compte_rendu}</p>
                        {signature}
                    }
                }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn Livret(jeton: StoredValue<String>) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client_public()
            .maitre_livret(&jeton.get_value())
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let choix = RwSignal::new(NOUVELLE.to_string());
    let intitule = RwSignal::new(String::new());
    let jour = RwSignal::new(aujourdhui().to_string());
    let niveau = RwSignal::new(String::new());
    let appreciation = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let observe_le: NaiveDate = match date_saisie(&jour.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        let n = match niveau_saisi(&niveau.get_untracked()) {
            Ok(n) => n,
            Err(m) => return erreur.set(Some(m)),
        };
        let code = choix.get_untracked();
        let (element_code, element_libelle) = if code == NOUVELLE {
            let l = intitule.get_untracked().trim().to_string();
            (code_de(&l), l)
        } else {
            let connues = liste
                .get_untracked()
                .and_then(Result::ok)
                .map(|v| competences(&v))
                .unwrap_or_default();
            let l = connues
                .into_iter()
                .find(|(c, _)| *c == code)
                .map(|(_, l)| l)
                .unwrap_or_default();
            (code, l)
        };
        let texte = appreciation.get_untracked().trim().to_string();
        if element_code.is_empty() || element_libelle.is_empty() || texte.is_empty() {
            return erreur.set(Some(
                "La compétence et l'appréciation sont obligatoires.".to_string(),
            ));
        }
        erreur.set(None);
        let saisie = SaisieLivretMaitre {
            element_code,
            element_libelle,
            observe_le,
            appreciation: texte,
            niveau: n,
        };
        ecriture.lancer(async move {
            session::client_public()
                .maitre_completer_livret(&jeton.get_value(), &saisie)
                .await?;
            intitule.set(String::new());
            appreciation.set(String::new());
            niveau.set(String::new());
            Ok("Observation ajoutée au livret.".to_string())
        });
    };
    view! {
        <section class="stg-groupe" aria-labelledby="ma-t-livret">
            <h2 id="ma-t-livret">"Livret d'apprentissage"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(v)) => {
                    let mut options = vec![(NOUVELLE.to_string(), "Une autre compétence".to_string())];
                    options.extend(competences(&v));
                    let lignes = if v.is_empty() {
                        view! { <p>"Le livret est encore vide."</p> }.into_any()
                    } else {
                        view! {
                            <ul class="stg-liste">
                                {v.into_iter().map(|l| {
                                    let auteur = if l.role == "maitre" { "entreprise" } else { "centre de formation" };
                                    let n = l.niveau.map(|n| format!(", niveau {n} sur 4")).unwrap_or_default();
                                    view! {
                                        <li>{format!(
                                            "{} ({auteur}, {}{n}) : {}",
                                            l.element_libelle,
                                            date_avec_annee(l.observe_le),
                                            l.appreciation,
                                        )}</li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    };
                    view! {
                        {lignes}
                        <Selection id="ma-l-c" libelle="Compétence" valeur=choix options=options/>
                    }.into_any()
                }
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                {move || (choix.get() == NOUVELLE).then(|| view! {
                    <ChampTexte id="ma-l-t" libelle="Compétence observée" valeur=intitule/>
                })}
                <ChampTexte id="ma-l-j" libelle="Observée le" valeur=jour genre="date" requis=true/>
                <ChampTexte id="ma-l-n" libelle="Niveau d'acquisition" valeur=niveau inputmode="numeric" aide="De 1 à 4 ; facultatif."/>
                <ZoneTexte id="ma-l-a" libelle="Votre appréciation" valeur=appreciation/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m><span></span></Alerte> })}
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecriture.en_cours>"Ajouter au livret"</Bouton></div>
            </form>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duree_et_code() {
        assert_eq!(duree_manquee(45), "45 min");
        assert_eq!(duree_manquee(180), "3 h");
        assert_eq!(duree_manquee(245), "4 h 05");
        assert_eq!(code_de("  Accueil du client ! "), "accueil-du-client");
        assert!(code_de("!!!").is_empty());
        assert!(code_de(&"a".repeat(90)).chars().count() == 40);
    }
}
