//! Employeur et ses paramètres de paie (taux AT, mobilité, effectif, prévoyance, santé) : saisis par un compte, validés par un autre.
//! Sans eux, aucun salarié de l'employeur ne se calcule.

use ent_types::paie_rh::{DeclarerEmployeurBody, EmployeurDto};
use ent_types::paie_rh16::MentionsEmployeurBody;
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, ChampTexte, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::dossier_paie::{corps_parametre, phrase_valeur, PARAMETRES_EMPLOYEUR};
use super::modele::phrase_periode;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub(super) fn Employeurs() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_employeurs().await }
    });
    let choisi = RwSignal::new(None::<Uuid>);
    let raison = RwSignal::new(String::new());
    let siret = RwSignal::new(String::new());
    let declarer = Callback::new(move |_| {
        let corps = DeclarerEmployeurBody {
            raison_sociale: raison.get_untracked(),
            siret: siret.get_untracked(),
            idcc: Some("3218".to_string()),
            logiciel_paie: None,
            gestionnaire_etablissement: None,
        };
        ecriture.lancer(async move {
            session::client().rh_declarer_employeur(&corps).await?;
            raison.set(String::new());
            siret.set(String::new());
            Ok("Employeur déclaré : saisissez maintenant ses paramètres de paie.".to_string())
        });
    });
    view! {
        <section class="rhe-section" aria-labelledby="emp-titre">
            <h2 id="emp-titre" class="vs-section-titre">"Employeur et paramètres de paie"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des employeurs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <ListeEmployeurs liste=l choisi=choisi/> }.into_any(),
            }}
            <section class="rhe-preuve" aria-label="Déclarer un employeur">
                <strong>"Déclarer un employeur (convention EPNL)"</strong>
                <ChampTexte id="emp-raison" libelle="Raison sociale" valeur=raison requis=true/>
                <ChampTexte id="emp-siret" libelle="SIRET (14 chiffres)" valeur=siret requis=true/>
                <div class="rhe-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=declarer>"Déclarer"</Bouton>
                </div>
            </section>
            {move || choisi.get().map(|id| view! {
                <Mentions employeur=id version=version ecriture=ecriture/>
                <Parametres employeur=id version=version ecriture=ecriture/>
            })}
        </section>
    }
}

#[component]
fn ListeEmployeurs(liste: Vec<EmployeurDto>, choisi: RwSignal<Option<Uuid>>) -> impl IntoView {
    if liste.is_empty() {
        return view! { <EtatVide titre="Aucun employeur" message="Déclarez l'employeur avant d'enrôler des salariés."/> }.into_any();
    }
    view! {
        <ul class="rhe-liste">
            {liste.into_iter().map(|e| {
                let id = e.id;
                view! {
                    <li class="rhe-ligne">
                        <strong>{e.raison_sociale}</strong>
                        <span class="texte-attenue">{format!("SIRET {}", e.siret)}</span>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>"Paramètres de paie"</Bouton>
                        <span class="texte-attenue">{match (&e.adresse, &e.code_ape) {
                            (Some(_), Some(c)) => format!("APE {c}"),
                            _ => "Adresse et code APE à saisir pour le bulletin".to_string(),
                        }}</span>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

/// Adresse et code APE, portés au bulletin de paie (`paie.calculer` : le serveur décide).
#[component]
fn Mentions(employeur: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let adresse = RwSignal::new(String::new());
    let ape = RwSignal::new(String::new());
    let actuel = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_employeurs().await }
    });
    // Rempli une seule fois : un rechargement de la section n'écrase pas une saisie en cours.
    let rempli = StoredValue::new(false);
    Effect::new(move |_| {
        if let Some(Ok(l)) = actuel.get() {
            if let Some(e) = l
                .into_iter()
                .find(|e| e.id == employeur && !rempli.get_value())
            {
                rempli.set_value(true);
                adresse.set(e.adresse.unwrap_or_default());
                ape.set(e.code_ape.unwrap_or_default());
            }
        }
    });
    let enregistrer = Callback::new(move |_| {
        let corps = MentionsEmployeurBody {
            adresse: adresse.get_untracked(),
            code_ape: ape.get_untracked().trim().to_uppercase(),
        };
        ecriture.lancer(async move {
            session::client().paie_definir_mentions_employeur(employeur, &corps).await?;
            Ok("Adresse et code APE enregistrés : ils figurent sur les bulletins validés à partir de maintenant.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Mentions de l'employeur au bulletin">
            <strong>"Mentions portées au bulletin"</strong>
            <ChampTexte id="emp-adresse" libelle="Adresse de l'employeur" valeur=adresse/>
            <ChampTexte id="emp-ape" libelle="Code APE (par exemple 85.31Z)" valeur=ape/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
            </div>
        </section>
    }
}

#[component]
fn Parametres(employeur: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().rh_params_employeur(employeur).await }
    });
    let code = RwSignal::new(String::new());
    let cle = RwSignal::new(String::new());
    let valeur = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let codes: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
        .chain(
            PARAMETRES_EMPLOYEUR
                .iter()
                .map(|p| (p.0.to_string(), p.1.to_string())),
        )
        .collect();
    let saisir = Callback::new(move |_| {
        let saisie = corps_parametre(
            employeur,
            &code.get_untracked(),
            &cle.get_untracked(),
            &valeur.get_untracked(),
            &du.get_untracked(),
            &source.get_untracked(),
        );
        ecriture.lancer(async move {
            let corps = saisie.map_err(ApiError::Invalide)?;
            session::client().rh_saisir_param_employeur(&corps).await?;
            valeur.set(String::new());
            Ok(
                "Valeur saisie : une autre personne doit la valider pour qu'elle s'applique."
                    .to_string(),
            )
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Paramètres de paie de l'employeur">
            <strong>"Paramètres de paie"</strong>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des paramètres…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun paramètre" message="Saisissez l'effectif, le taux accidents du travail et, selon le cas, mobilité, prévoyance et santé."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rhe-liste">
                        {l.into_iter().map(|p| {
                            let id = p.id;
                            let libelle = PARAMETRES_EMPLOYEUR.iter().find(|x| x.0 == p.code).map_or(p.code.clone(), |x| x.1.to_string());
                            let saisi = p.etat == "saisi";
                            let etat = match p.etat.as_str() {
                                "saisi" => "à valider",
                                "valide" => "validé",
                                _ => "remplacé",
                            };
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{if p.cle.is_empty() { libelle } else { format!("{libelle}, {}", p.cle) }}</strong>
                                    <span>{phrase_valeur(&p.unite, p.valeur)}</span>
                                    <span>{phrase_periode(p.du, p.au)}</span>
                                    <span class="texte-attenue">{format!("{etat} ; source : {}", p.source_texte)}</span>
                                    {saisi.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_valider_param_employeur(id).await?;
                                                Ok("Valeur validée.".to_string())
                                            });
                                        })>"Valider"</Bouton>
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().rh_retirer_param_employeur(id).await?;
                                                Ok("Valeur retirée.".to_string())
                                            });
                                        })>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <Selection id="par-code" libelle="Paramètre" valeur=code options=codes requis=true/>
            {move || PARAMETRES_EMPLOYEUR.iter().any(|p| p.0 == code.get() && p.3).then(|| {
                let options = vec![
                    (String::new(), "Choisir…".to_string()),
                    ("cadre".to_string(), "Cadre".to_string()),
                    ("non_cadre".to_string(), "Non cadre".to_string()),
                ];
                view! { <Selection id="par-cle" libelle="Population" valeur=cle options=options requis=true/> }
            })}
            <ChampTexte id="par-valeur" libelle="Valeur" valeur=valeur requis=true/>
            <ChampTexte id="par-du" libelle="Applicable à partir du" valeur=du genre="date" requis=true/>
            <ChampTexte id="par-source" libelle="Source (notification, contrat de prévoyance…)" valeur=source requis=true/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=saisir>"Saisir la valeur"</Bouton>
            </div>
        </section>
    }
}
