//! « Qui paie » : les comptes payeurs d'un enfant (partage, moyen de paiement, quotient, tranche imposée, manques) et la
//! liste des comptes incomplets avant l'émission. Montants et motif : le serveur ne les rend qu'à qui gère la facturation.

use ent_web_api::finances_comptes_types::{
    CompteEnfantDto, OrdreFratrie, RegleFratrieDto, TrancheImposeeBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EtatVide, Niveau, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{annee_scolaire_de, euros, libelle_mode};
use crate::modules::finances::modele::centimes_depuis_saisie;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn annee_du_jour() -> RwSignal<String> {
    RwSignal::new(annee_scolaire_de(chrono::Utc::now().date_naive()))
}

#[component]
pub fn QuiPaie(eleve: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let annee = annee_du_jour();
    let ressource = LocalResource::new(move || {
        let _ = version.get();
        let a = annee.get();
        async move {
            session::client()
                .finances_comptes_de_l_eleve(eleve, &a)
                .await
        }
    });
    view! {
        <section class="fgc-section" aria-labelledby="fgp-qui">
            <h2 id="fgp-qui" class="vs-section-titre">"Qui paie"</h2>
            <GardeAlternee eleve=eleve ecriture=ecriture version=version/>
            <ChampTexte id="fgq-annee" libelle="Année scolaire" valeur=annee aide="Par exemple 2026-2027."/>
            {move || match ressource.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux comptes payeurs de cet élève."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun compte payeur" message="Personne n'est désigné pour payer pour cet élève."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="fgc-groupes">
                        {l.into_iter().map(|c| view! { <Compte c=c annee=annee.get_untracked() ecriture=ecriture/> }).collect_view()}
                    </div>
                }.into_any(),
            }}
        </section>
    }
}

/// FAC-219 : repas et activités d'un jour au parent qui héberge l'enfant ce jour-là. Montré seulement si le dossier porte
/// une résidence alternée (ou si l'option est déjà activée) et si la personne tient les engagements.
#[component]
fn GardeAlternee(eleve: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let etat = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().finances_alternance(eleve).await }
    });
    view! {
        {move || etat.get().and_then(Result::ok).filter(|e| e.garde_alternee || e.actif).map(|e| view! {
            <label class="rangee">
                <input type="checkbox" prop:checked=e.actif on:change=move |ev| {
                    let actif = event_target_checked(&ev);
                    ecriture.lancer(async move {
                        session::client().finances_regler_alternance(eleve, actif).await?;
                        Ok("Réglage enregistré. Il s'applique aux prochaines préparations de repas et d'activités.".to_string())
                    });
                }/>
                "Garde alternée : facturer chaque repas ou activité d'un jour au parent qui a l'enfant ce jour-là"
            </label>
        })}
    }
}

#[component]
fn Compte(c: CompteEnfantDto, annee: String, ecriture: Ecriture) -> impl IntoView {
    let gerer = use_droits_moteur().get_untracked().peut_gerer_facturation();
    let foyer = c.foyer_id;
    let titre = if c.compte_propre {
        format!("{} (paie seul)", c.libelle)
    } else {
        c.libelle.clone()
    };
    let moyen = format!(
        "{} · {}",
        libelle_mode(&c.mode_paiement),
        match (c.mandats_actifs, c.rib_connu) {
            (0, false) => "aucun RIB",
            (0, true) => "RIB connu, pas de mandat actif",
            (1, _) => "un mandat actif",
            _ => "plusieurs mandats actifs",
        }
    );
    let quotient = match (&c.tranche_imposee, c.quotient_centimes, c.quotient_saisi) {
        (Some(t), _, _) => match (t.quotient_centimes, &t.motif) {
            (Some(q), Some(m)) => format!("Tranche imposée : quotient de {} ({m})", euros(q)),
            _ => "Une tranche est imposée à ce compte.".to_string(),
        },
        (None, Some(q), _) => format!("Quotient familial : {}", euros(q)),
        (None, None, true) => "Quotient familial saisi.".to_string(),
        (None, None, false) => "Aucun quotient familial saisi.".to_string(),
    };
    let payeurs = if c.payeurs.is_empty() {
        "Aucun payeur nommé".to_string()
    } else {
        format!("Payé par {}", c.payeurs.join(", "))
    };
    let partage = (!c.en_partage.is_empty()).then(|| {
        format!(
            "Voient aussi les factures, sans payer : {}",
            c.en_partage.join(", ")
        )
    });
    let impose = c.tranche_imposee.is_some();
    view! {
        <article class="fgc-groupe" aria-label=titre.clone()>
            <h3 class="fgc-titre">{titre.clone()}</h3>
            <p>{payeurs}</p>
            {partage.map(|p| view! { <p class="texte-attenue">{p}</p> })}
            <p class="texte-attenue">{moyen}</p>
            <p>{quotient}</p>
            {(gerer && c.mandats.len() > 1).then(|| view! {
                <ul class="fgc-liste" aria-label="Mandat à prélever">
                    {c.mandats.iter().map(|m| {
                        let id = m.id;
                        let texte = format!(
                            "{} · {} signé le {}",
                            m.payeur.clone().unwrap_or_else(|| "Payeur non précisé".to_string()),
                            m.rum,
                            m.signe_le.format("%d/%m/%Y")
                        );
                        let libelle = format!("Prélever ce mandat : {texte}");
                        let choisir = Callback::new(move |_| ecriture.lancer(async move {
                            session::client().finances_designer_mandat(foyer, id).await?;
                            Ok("Mandat désigné : les prochains prélèvements partiront de lui.".to_string())
                        }));
                        view! {
                            <li class="fgc-ligne">
                                <span>{texte}</span>
                                {if m.designe {
                                    view! { <Badge libelle="Prélevé".to_string() ton=TonEtat::Neutre/> }.into_any()
                                } else {
                                    view! {
                                        <Bouton variante=Variante::Secondaire libelle_accessible=libelle on_click=choisir>
                                            "Prélever celui-ci"
                                        </Bouton>
                                    }.into_any()
                                }}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            {c.manques.into_iter().map(|m| view! {
                <Badge libelle=format!("Manque : {m}") ton=TonEtat::Avertissement/>
            }).collect_view()}
            {gerer.then(|| view! {
                <details>
                    <summary>"Saisir le quotient ou imposer une tranche"</summary>
                    <FormulaireQuotient foyer=foyer annee=annee.clone() ecriture=ecriture/>
                    <FormulaireTranche foyer=foyer annee=annee.clone() impose=impose ecriture=ecriture/>
                </details>
            })}
        </article>
    }
}

#[component]
fn FormulaireQuotient(foyer: Uuid, annee: String, ecriture: Ecriture) -> impl IntoView {
    let montant = RwSignal::new(String::new());
    let parts = RwSignal::new("2".to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = centimes_depuis_saisie(&montant.get_untracked());
        let p = parts
            .get_untracked()
            .trim()
            .replace(',', ".")
            .parse::<f32>()
            .ok();
        match (q, p) {
            (Ok(q), Some(p)) if (0.1..=20.0).contains(&p) => {
                erreur.set(None);
                let annee = annee.clone();
                let parts_x100 = (p * 100.0).round() as i32;
                ecriture.lancer(async move {
                    session::client()
                        .finances_saisir_quotient(foyer, &annee, q, parts_x100)
                        .await?;
                    Ok(
                        "Quotient familial enregistré. Il s'applique aux prochains calculs."
                            .to_string(),
                    )
                });
            }
            (Err(m), _) => erreur.set(Some(m)),
            _ => erreur.set(Some("Nombre de parts entre 0,1 et 20.".to_string())),
        }
    };
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <ChampTexte id=format!("fgq-qf-{foyer}") libelle="Quotient familial (euros)" valeur=montant inputmode="decimal"/>
            <ChampTexte id=format!("fgq-parts-{foyer}") libelle="Nombre de parts" valeur=parts inputmode="decimal"/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le quotient"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn FormulaireTranche(
    foyer: Uuid,
    annee: String,
    impose: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let a = annee.clone();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match centimes_depuis_saisie(&montant.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(_) if motif.get_untracked().trim().chars().count() < 3 => {
                erreur.set(Some("Indiquez le motif de la décision.".to_string()))
            }
            Ok(q) => {
                erreur.set(None);
                let corps = TrancheImposeeBody {
                    annee_scolaire: a.clone(),
                    quotient_centimes: q,
                    motif: motif.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client()
                        .finances_imposer_tranche(foyer, &corps)
                        .await?;
                    Ok("Tranche imposée. Elle s'applique aux prochains calculs ; les pièces émises ne changent pas.".to_string())
                });
            }
        }
    };
    let retirer = Callback::new(move |_| {
        let annee = annee.clone();
        ecriture.lancer(async move {
            session::client()
                .finances_retirer_tranche(foyer, &annee)
                .await?;
            Ok("Tranche retirée : le quotient saisi reprend sa place.".to_string())
        });
    });
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <ChampTexte id=format!("fgt-qf-{foyer}") libelle="Quotient retenu (euros)" valeur=montant inputmode="decimal"
                aide="La grille s'applique à cette valeur, à la place du quotient saisi."/>
            <ChampTexte id=format!("fgt-motif-{foyer}") libelle="Motif de la décision" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Imposer la tranche"</Bouton>
                {impose.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=retirer>"Retirer la tranche"</Bouton>
                })}
            </div>
        </form>
    }
}

/// Ce qui manque aux comptes avant d'émettre, filtrable par nom d'élève, de payeur ou par manque.
#[component]
pub fn ComptesIncomplets() -> impl IntoView {
    let annee = annee_du_jour();
    let filtre = RwSignal::new(String::new());
    let ouvert = RwSignal::new(false);
    let ressource = LocalResource::new(move || {
        let a = annee.get();
        let demande = ouvert.get();
        async move {
            if !demande {
                return Ok(Vec::new());
            }
            session::client().finances_comptes_incomplets(&a).await
        }
    });
    view! {
        <section class="fgc-section" aria-labelledby="fgp-incomplets">
            <h2 id="fgp-incomplets" class="vs-section-titre">"Comptes incomplets avant l'émission"</h2>
            <p class="texte-attenue">"Mandat ou quotient manquant, aucun payeur avec un compte de connexion."</p>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(true))>"Contrôler les comptes"</Bouton>
            </div>
            {move || ouvert.get().then(|| view! {
                <div class="fgc-filtres">
                    <ChampTexte id="fgi-annee" libelle="Année scolaire" valeur=annee/>
                    <ChampTexte id="fgi-filtre" libelle="Filtrer" valeur=filtre aide="Élève, payeur ou ce qui manque."/>
                </div>
                {move || match ressource.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let f = filtre.get().trim().to_lowercase();
                        let l: Vec<_> = l.into_iter().filter(|x| {
                            f.is_empty()
                                || format!("{} {} {}", x.eleve, x.payeurs.join(" "), x.manques.join(" "))
                                    .to_lowercase()
                                    .contains(&f)
                        }).collect();
                        if l.is_empty() {
                            view! { <EtatVide titre="Rien à compléter" message="Aucun compte ne correspond."/> }.into_any()
                        } else {
                            view! {
                                <table class="fgc-tableau">
                                    <caption class="sr-only">"Comptes incomplets"</caption>
                                    <thead><tr>
                                        <th scope="col">"Élève"</th><th scope="col">"Compte"</th><th scope="col">"Manque"</th>
                                    </tr></thead>
                                    <tbody>
                                        {l.into_iter().map(|x| view! {
                                            <tr>
                                                <td>{x.eleve}</td>
                                                <td>{if x.payeurs.is_empty() { x.libelle } else { x.payeurs.join(", ") }}</td>
                                                <td>{x.manques.join(" ; ")}</td>
                                            </tr>
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            }.into_any()
                        }
                    }
                }}
            })}
        </section>
    }
}

/// Case de l'établissement : sur qui compte-t-on le rang de fratrie (réductions).
#[component]
pub fn RegleFratrie(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let ressource = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().finances_regle_fratrie().await }
    });
    view! {
        {move || ressource.get().and_then(Result::ok).map(|r| {
            let parametrer = moteur.get().a_etablissement("facturation.parametrer");
            view! {
                <section class="fgc-section" aria-labelledby="fgp-fratrie">
                    <h2 id="fgp-fratrie" class="vs-section-titre">"Rang de fratrie"</h2>
                    <label class="fgc-case">
                        <input type="checkbox" prop:checked=r.par_foyer_de_vie disabled=!parametrer
                            on:change=move |ev| {
                                let regle = RegleFratrieDto { par_foyer_de_vie: event_target_checked(&ev), ordre: None };
                                ecriture.lancer(async move {
                                    session::client().finances_regler_fratrie(regle).await?;
                                    Ok("Règle de fratrie enregistrée. Elle s'applique aux prochains calculs.".to_string())
                                });
                            }/>
                        " Compter les enfants de tous les comptes d'un même foyer de vie"
                    </label>
                    <p class="texte-attenue">"Décochée, le rang se compte sur les enfants payés par le même compte."</p>
                    <label for="fgp-fratrie-ordre">"Premier enfant de la fratrie"</label>
                    <select id="fgp-fratrie-ordre" disabled=!parametrer
                        on:change=move |ev| {
                            let regle = RegleFratrieDto {
                                par_foyer_de_vie: r.par_foyer_de_vie,
                                ordre: Some(OrdreFratrie::depuis_code(&event_target_value(&ev))),
                            };
                            ecriture.lancer(async move {
                                session::client().finances_regler_fratrie(regle).await?;
                                Ok("Règle de fratrie enregistrée. Elle s'applique aux prochains calculs.".to_string())
                            });
                        }>
                        {OrdreFratrie::TOUS.map(|o| view! {
                            <option value=o.code() selected=r.ordre.unwrap_or_default() == o>{o.libelle()}</option>
                        }).collect_view()}
                    </select>
                </section>
            }
        })}
    }
}
