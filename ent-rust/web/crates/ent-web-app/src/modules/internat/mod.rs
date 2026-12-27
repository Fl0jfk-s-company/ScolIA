//! **Internat** (socle 41, lot I2 « La nuit ») : « Ce soir » (appels de la nuit, cas), vue d'appel avec pointage en un geste,
//! clôture et validation.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Ce soir : appels de la nuit, ouverture d'un appel, cas | `/web/internat` | `internat.lire` ou `internat.appel` |
//! | Un appel : pointage par chambre, clôture, validation | `/web/internat/appels/:id` | `internat.appel`, `internat.appel.valider` |
//!
//! Routes d'`ent-api` utilisées, inchangées : `/internat/appels*`, `/internat/cas`. L'écran ne calcule aucun droit : le
//! serveur juge (périmètre, état de l'appel, élèves protégés jamais nommés). Après clôture, une correction demande un motif
//! codé (R-IT17). Logique pure : `modele.rs`.

pub mod confirme;
pub mod demandes;
pub mod exercices;
pub mod famille;
pub mod groupes;
pub mod hebergement;
pub mod modele;
pub mod modele_commun;
pub mod modele_demandes;
pub mod modele_exercices;
pub mod modele_famille;
pub mod modele_groupes;
pub mod modele_hebergement;
pub mod modele_securite;
pub mod modele_sorties;
pub mod modele_temps;
pub mod modele_vie;
pub mod modele_vigilances;
pub mod nuit;
pub mod organisation;
pub mod personnes;
pub mod presents;
pub mod rentree;
pub mod rentree_gestes;
pub mod saisie;
pub mod securite;
pub mod sorties;
pub mod temps;
pub mod vie;
pub mod vigilances;
// Lots I1, I6, I7a, I8, I9a, I12 : plan, encadrement, bilans, installation, nuits du mois, registre.
pub mod bilans;
pub mod encadrement;
pub mod installation;
pub mod modele_pilotage;
pub mod nuits_mois;
pub mod plan;
pub mod purges;
pub mod registre;

use chrono::NaiveDate;
use ent_types::internat_nuit::{AppelDto, AppelLigneDto, AppelOuvertureDto, PointageSaisieDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, Statistique, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

use modele::{
    action_suivante, alertes_ligne, avancement, libelle_etat_appel, libelle_marque,
    libelle_nature_cas, libelle_perimetre, libelle_type_appel, lieu_ligne, marques_possibles,
    message_cloture, message_validation, nom_cas, nom_ligne, ordonner_appels, par_chambre,
    pointage_possible, ton_etat_appel, ton_marque, TYPES_APPEL,
};
use modele_commun::nuit_en_cours;

/// Adresse de la page d'un appel.
pub fn adresse_appel(id: Uuid) -> String {
    format!("/web/internat/appels/{id}")
}

/// Page « Ce soir » : `/web/internat`.
#[component]
pub fn PageInternat() -> impl IntoView {
    // La nuit est posée après l'hydratation : aucune date dans le HTML rendu côté serveur.
    let nuit = RwSignal::new(None::<NaiveDate>);
    Effect::new(move |_| nuit.set(Some(nuit_en_cours(chrono::Local::now().naive_local()))));
    let version = RwSignal::new(0u32);
    let moteur = crate::noyau::coquille::use_droits_moteur();
    view! {
        <Title text="Internat"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Internat : ce soir".to_string()
            sous_titre="Appels de la nuit et cas ouverts. L'appel se fait chambre par chambre, en un geste par élève.".to_string()
        />
        {move || match nuit.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(n) => view! {
                <p class="texte-attenue">{format!("Nuit du {}", date_longue(n))}</p>
                <nav aria-label="Autres écrans de l'internat" class="ui-actions">
                    <LienBouton href="/web/internat/demandes".to_string() variante=Variante::Secondaire>"Absences et sorties à traiter"</LienBouton>
                    <LienBouton href="/web/internat/presents".to_string() variante=Variante::Secondaire>"Présents de la nuit"</LienBouton>
                    <LienBouton href="/web/internat/nuit".to_string() variante=Variante::Secondaire>"La nuit en un coup d'œil"</LienBouton>
                    <LienBouton href="/web/internat/rentree".to_string() variante=Variante::Secondaire>"Rentrée"</LienBouton>
                    <LienBouton href="/web/internat/saisie".to_string() variante=Variante::Secondaire>"Saisie de la nuit"</LienBouton>
                    <LienBouton href="/web/internat/groupes".to_string() variante=Variante::Secondaire>"Sorties de groupe"</LienBouton>
                    <LienBouton href="/web/internat/exercices".to_string() variante=Variante::Secondaire>"Exercices de sécurité"</LienBouton>
                    <LienBouton href="/web/internat/personnes".to_string() variante=Variante::Secondaire>"Correspondants et tiers"</LienBouton>
                    <LienBouton href="/web/internat/temps".to_string() variante=Variante::Secondaire>"Études et activités"</LienBouton>
                    {move || moteur.get().a("internat.gerer").then(|| view! {
                        <LienBouton href="/web/internat/organisation".to_string() variante=Variante::Secondaire>"Organiser la nuit"</LienBouton>
                    })}
                    {move || (!moteur.get().a("internat.lire") && moteur.get().a("conservation.lots.valider")).then(|| view! {
                        <LienBouton href="/web/internat/registre".to_string() variante=Variante::Secondaire>"Données à échéance"</LienBouton>
                    })}
                    {move || moteur.get().a("internat.lire").then(|| view! {
                        <LienBouton href="/web/internat/plan".to_string() variante=Variante::Secondaire>"Plan des lits et séjours"</LienBouton>
                        <LienBouton href="/web/internat/encadrement".to_string() variante=Variante::Secondaire>"Encadrement de nuit"</LienBouton>
                        <LienBouton href="/web/internat/registre".to_string() variante=Variante::Secondaire>"Registre et indicateurs"</LienBouton>
                    })}
                    {move || moteur.get().a("internat.gerer").then(|| view! {
                        <LienBouton href="/web/internat/bilans".to_string() variante=Variante::Secondaire>"Bilans de la semaine"</LienBouton>
                        <LienBouton href="/web/internat/installation".to_string() variante=Variante::Secondaire>"Campagne d'installation"</LienBouton>
                        <LienBouton href="/web/internat/nuits-mois".to_string() variante=Variante::Secondaire>"Nuits du mois"</LienBouton>
                    })}
                </nav>
                {move || moteur.get().a("internat.appel").then(|| view! {
                    <SectionOuverture nuit=n version=version/>
                })}
                <SectionAppels nuit=n version=version/>
                <SectionCas nuit=n/>
            }.into_any(),
        }}
    }
}

#[component]
fn SectionOuverture(nuit: NaiveDate, version: RwSignal<u32>) -> impl IntoView {
    let type_appel = RwSignal::new("soir".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvrir = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let corps = AppelOuvertureDto {
            nuit: Some(nuit),
            type_appel: type_appel.get_untracked(),
            perimetre: "internat".to_string(),
            batiment_id: None,
            zone_id: None,
            liste_id: None,
            complementaire: false,
        };
        ecriture.lancer(async move {
            let v = session::client().internat_ouvrir_appel(&corps).await?;
            Ok(format!(
                "Appel ouvert : {} ({} attendus).",
                libelle_type_appel(&v.appel.type_appel),
                v.appel.nb_attendus
            ))
        });
    };
    let options: Vec<(String, String)> = TYPES_APPEL
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <section class="classe-section" aria-labelledby="int-ouvrir">
            <h2 id="int-ouvrir">"Ouvrir un appel"</h2>
            <form on:submit=ouvrir novalidate=true>
                <Selection id="int-type" libelle="Type d'appel" valeur=type_appel options=options
                    aide="L'appel couvre tout l'internat ; la liste des attendus est figée à l'ouverture."/>
                <Bouton soumettre=true variante=Variante::Primaire
                    en_cours=Signal::derive(move || ecriture.en_cours.get())>
                    "Ouvrir l'appel"
                </Bouton>
            </form>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn SectionAppels(nuit: NaiveDate, version: RwSignal<u32>) -> impl IntoView {
    let appels = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_appels(nuit).await }
    });
    view! {
        <section class="classe-section" aria-labelledby="int-appels">
            <h2 id="int-appels">"Appels de la nuit"</h2>
            {move || match appels.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des appels…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| appels.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucun appel n'est encore ouvert pour cette nuit."</p>
                }.into_any(),
                Some(Ok(l)) => view! { <ListeAppels appels=ordonner_appels(l)/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ListeAppels(appels: Vec<AppelDto>) -> impl IntoView {
    view! {
        <ul class="ui-liste">
            {appels.into_iter().map(|a| {
                let href = adresse_appel(a.id);
                let ecarts = a.nb_ecarts.map(|n| format!(" · {n} écart(s)")).unwrap_or_default();
                let complement = if a.complement > 0 { format!(" (complément {})", a.complement) } else { String::new() };
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">
                                {format!("{}{}", libelle_type_appel(&a.type_appel), complement)}
                            </span>
                            <span class="ui-liste__detail">
                                {format!("{} · {} attendus{}", libelle_perimetre(&a.perimetre), a.nb_attendus, ecarts)}
                            </span>
                            <span class="ui-liste__detail">
                                <Badge libelle=libelle_etat_appel(&a.etat) ton=ton_etat_appel(&a.etat)/>
                                {a.a_posteriori.then(|| view! { <Badge libelle="Saisi après la nuit"/> })}
                            </span>
                        </div>
                        <LienBouton href=href variante=Variante::Secondaire>"Ouvrir"</LienBouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn SectionCas(nuit: NaiveDate) -> impl IntoView {
    let cas = LocalResource::new(move || async move { session::client().internat_cas(nuit).await });
    view! {
        <section class="classe-section" aria-labelledby="int-cas">
            <h2 id="int-cas">"Cas de la nuit"</h2>
            {move || match cas.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des cas…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| cas.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <p class="texte-attenue">"Aucun cas ouvert."</p>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|c| {
                            let issue = c.issue.clone();
                            let suivre = format!("/web/internat/cas/{}", c.id);
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{nom_cas(&c)}</span>
                                        <span class="ui-liste__detail">{libelle_nature_cas(&c.nature)}</span>
                                        <span class="ui-liste__detail">
                                            {match issue {
                                                Some(i) => view! { <Badge libelle=format!("Clos : {i}") ton=ent_web_ui::TonEtat::Ok/> }.into_any(),
                                                None => view! { <Badge libelle="Ouvert" ton=ent_web_ui::TonEtat::Avertissement/> }.into_any(),
                                            }}
                                        </span>
                                    </div>
                                    <LienBouton href=suivre variante=Variante::Secondaire>"Suivre"</LienBouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Page d'un appel : `/web/internat/appels/:id`.
#[component]
pub fn PageAppelInternat() -> impl IntoView {
    let params = use_params_map();
    let id = move || {
        params
            .read()
            .get("id")
            .and_then(|s| Uuid::parse_str(&s).ok())
    };
    let version = RwSignal::new(0u32);
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move {
            match id() {
                Some(i) => session::client().internat_vue_appel(i).await,
                None => Err(ApiError::Introuvable("identifiant invalide".into())),
            }
        }
    });
    view! {
        <Title text="Appel de l'internat"/>
        {move || match vue.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de l'appel…"/> }.into_any(),
            Some(Err(ApiError::Introuvable(_))) => view! {
                <EtatVide titre="Appel introuvable" message="Il n'existe pas, ou vous n'y avez pas accès.">
                    <LienBouton href="/web/internat".to_string() variante=Variante::Secondaire>"Retour à ce soir"</LienBouton>
                </EtatVide>
            }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/>
            }.into_any(),
            Some(Ok(v)) => {
                let pdf_appel_internat = format!("/web/api/internat/appels/{}/pdf", v.appel.id);
                view! {
                    <VueAppel vue=v version=version/>
                    <p><a href=pdf_appel_internat download="appel-internat.pdf">"Télécharger la liste en PDF"</a></p>
                }.into_any()
            }
        }}
    }
}

#[component]
fn VueAppel(vue: ent_types::internat_nuit::AppelVueDto, version: RwSignal<u32>) -> impl IntoView {
    let appel = vue.appel.clone();
    let id = appel.id;
    let etat = appel.etat.clone();
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let attendus = vue.lignes.len();
    let titre = libelle_type_appel(&appel.type_appel);
    let action = action_suivante(&etat);
    let etat_action = etat.clone();
    let lancer_action = move |_| {
        let etat = etat_action.clone();
        ecriture.lancer(async move {
            if etat == "ouvert" {
                let r = session::client().internat_cloturer(id).await?;
                Ok(message_cloture(r.cas_ouverts.len()))
            } else {
                let r = session::client().internat_valider(id).await?;
                Ok(message_validation(&r.urgence, r.nb_ecarts, r.cas_ouverts))
            }
        });
    };
    let pointable = pointage_possible(&etat);
    let groupes = par_chambre(&vue.lignes);
    view! {
        <EnTetePage
            surtitre="Internat".to_string()
            titre=titre
            sous_titre=format!("{} · nuit du {}", libelle_perimetre(&appel.perimetre), date_longue(appel.nuit))
        />
        <p>
            <Badge libelle=libelle_etat_appel(&etat) ton=ton_etat_appel(&etat)/>
        </p>
        <div class="ui-grille-stats">
            <Statistique libelle="Pointés" valeur=Signal::derive({
                let t = avancement(vue.nb_pointes, attendus);
                move || t.clone()
            })/>
            <Statistique libelle="Écarts avec l'attendu actuel" valeur=Signal::derive({
                let n = vue.ecarts_avec_attendu_actuel.len().to_string();
                move || n.clone()
            })/>
        </div>
        <RetourEcriture ecriture=ecriture/>
        {action.map(|a| view! {
            <Bouton variante=Variante::Primaire
                en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(lancer_action)>
                {a}
            </Bouton>
        })}
        {(!pointable).then(|| view! {
            <p class="texte-attenue">
                "Cet appel n'est plus ouvert. Une correction reste possible : elle demande un motif et reste à l'historique."
            </p>
        })}
        {groupes.into_iter().map(|(chambre, lignes)| view! {
            <section class="classe-section" aria-label=format!("Chambre {chambre}")>
                <h2>{if chambre == "Sans chambre" { chambre.clone() } else { format!("Chambre {chambre}") }}</h2>
                <ul class="ui-liste">
                    {lignes.into_iter().map(|l| view! {
                        <LigneAppel appel_id=id ligne=l pointable=pointable ecriture=ecriture/>
                    }).collect_view()}
                </ul>
            </section>
        }).collect_view()}
    }
}

#[component]
fn LigneAppel(
    appel_id: Uuid,
    ligne: AppelLigneDto,
    pointable: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let eleve_id = ligne.eleve_id;
    let nom = nom_ligne(&ligne);
    let lieu = lieu_ligne(&ligne);
    let alertes = alertes_ligne(&ligne);
    let marque = ligne.marque.clone();
    let statut = StoredValue::new(ligne.statut.clone());
    let pointer = move |code: &'static str| {
        let corps = PointageSaisieDto {
            eleve_id,
            marque: code.to_string(),
            note: None,
            retour_attendu: None,
            a: None,
            appareil_id: None,
            motif_correction_code: None,
            motif_correction_texte: None,
        };
        let libelle = libelle_marque(code);
        ecriture.lancer(async move {
            session::client().internat_pointer(appel_id, &corps).await?;
            Ok(format!("Pointage enregistré : {libelle}."))
        });
    };
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{nom}</span>
                <span class="ui-liste__detail">{lieu}</span>
                <span class="ui-liste__detail">
                    {match marque {
                        Some(m) => view! { <Badge libelle=libelle_marque(&m) ton=ton_marque(&m)/> }.into_any(),
                        None => view! { <Badge libelle="Pas encore pointé"/> }.into_any(),
                    }}
                </span>
                {alertes.into_iter().map(|a| view! { <span class="ui-liste__detail">{a}</span> }).collect_view()}
            </div>
            {(!pointable).then(|| view! {
                <Correction appel_id=appel_id eleve_id=eleve_id statut=statut.get_value() ecriture=ecriture/>
            })}
            {pointable.then(|| view! {
                <div class="ui-liste__actions" role="group" aria-label="Pointer">
                    {marques_possibles(&statut.get_value()).iter().map(|(code, libelle)| {
                        let code: &'static str = code;
                        view! {
                            <Bouton variante=Variante::Secondaire
                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| pointer(code))>
                                {*libelle}
                            </Bouton>
                        }
                    }).collect_view()}
                </div>
            })}
        </li>
    }
}

/// Correction d'un pointage après clôture (R-IT17) : nouvelle marque et motif codé ; le serveur
/// vérifie le droit (`internat.appel.valider`), garde l'historique et prévient si l'appel est validé.
#[component]
fn Correction(appel_id: Uuid, eleve_id: Uuid, statut: String, ecriture: Ecriture) -> impl IntoView {
    let moteur = crate::noyau::coquille::use_droits_moteur();
    let ouvert = RwSignal::new(false);
    let marque = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let precision = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        erreur.set(None);
        let (m, code) = (marque.get_untracked(), motif.get_untracked());
        if m.is_empty() || code.is_empty() {
            return erreur.set(Some("Choisissez le nouveau pointage et le motif.".into()));
        }
        let texte = precision.get_untracked().trim().to_string();
        if code == "autre" && texte.is_empty() {
            return erreur.set(Some("Précisez le motif.".into()));
        }
        let corps = PointageSaisieDto {
            eleve_id,
            marque: m,
            note: None,
            retour_attendu: None,
            a: None,
            appareil_id: None,
            motif_correction_code: Some(code),
            motif_correction_texte: (!texte.is_empty()).then_some(texte),
        };
        ecriture.lancer(async move {
            session::client().internat_pointer(appel_id, &corps).await?;
            Ok("Pointage corrigé.".to_string())
        });
    };
    let marques: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            marques_possibles(&statut)
                .iter()
                .map(|(c, l)| (c.to_string(), l.to_string())),
        )
        .collect();
    let motifs: Vec<(String, String)> = [
        ("", "Choisir…"),
        ("oubli", "Oubli"),
        ("erreur_saisie", "Erreur de saisie"),
        ("information_tardive", "Information arrivée tard"),
        ("rattrapage", "Rattrapage"),
        ("autre", "Autre (à préciser)"),
    ]
    .iter()
    .map(|(c, l)| (c.to_string(), l.to_string()))
    .collect();
    let marques = StoredValue::new(marques);
    let motifs = StoredValue::new(motifs);
    view! {
        {move || moteur.get().a("internat.appel.valider").then(|| view! {
            <div class="ui-liste__actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
                    {move || if ouvert.get() { "Annuler" } else { "Corriger" }}
                </Bouton>
                {move || ouvert.get().then(|| view! {
                    <form class="pile" on:submit=envoyer novalidate>
                        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                        <Selection id=format!("cor-marque-{eleve_id}") libelle="Nouveau pointage" valeur=marque options=marques.get_value()/>
                        <Selection id=format!("cor-motif-{eleve_id}") libelle="Motif" valeur=motif options=motifs.get_value()/>
                        <ChampTexte id=format!("cor-precision-{eleve_id}") libelle="Précision" valeur=precision autocomplete="off"/>
                        <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>
                            "Enregistrer la correction"
                        </Bouton>
                    </form>
                })}
            </div>
        })}
    }
}
