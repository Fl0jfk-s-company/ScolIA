//! Budget (socle 48, lot CG2) : versions (brouillon, proposé, voté), lignes par compte de charge ou de produit, vote et suivi
//! voté / réalisé / disponible. L'écran n'ajoute aucune règle : droits `budget.*`, transitions, figement de la version votée et
//! calcul du réalisé sont ceux du serveur.

use ent_types::comptabilite::{
    BudgetDetailDto, BudgetDto, CreerBudgetBody, LigneBudgetBody, LignesBudgetLotBody,
    PropositionBudgetBody, PropositionBudgetDto, SuiviBudgetDto, SuiviBudgetLigneDto,
    VariationBudgetBody, VoterBudgetBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn libelle_etat_budget(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "brouillon",
        "propose" => "proposé à l'instance",
        "vote" => "voté",
        _ => "état inconnu",
    }
}

/// « Version 2, décision modificative, voté : charges 1 200,00 €, produits 1 000,00 € ».
pub fn phrase_budget(b: &BudgetDto) -> String {
    let nature = if b.nature == "initial" {
        "budget initial"
    } else {
        "décision modificative"
    };
    let mut s = format!(
        "Version {} ({}), {} : charges {}, produits {}",
        b.version,
        nature,
        libelle_etat_budget(&b.etat),
        euros(b.total_charges_centimes),
        euros(b.total_produits_centimes)
    );
    if let (Some(d), Some(i)) = (b.date_vote, b.instance.as_deref()) {
        s.push_str(&format!(" — voté le {} par {}", d.format("%d/%m/%Y"), i));
        if let Some(r) = b.deliberation_ref.as_deref() {
            s.push_str(&format!(" ({r})"));
        }
    }
    s.push('.');
    s
}

/// Niveau d'alerte d'une ligne de suivi, en mots.
pub fn libelle_niveau(niveau: &str) -> &'static str {
    match niveau {
        "alerte_80" => "80 % atteints",
        "depasse" => "budget dépassé",
        "hors_budget" => "hors budget",
        _ => "dans le budget",
    }
}

/// Une ligne de suivi : « 706100 Scolarité : voté 160,00 €, réalisé 145,50 €, disponible 14,50 € (90 %, 80 % atteints) ».
pub fn ligne_suivi(l: &SuiviBudgetLigneDto) -> String {
    let taux = l
        .taux_pour_cent
        .map(|t| format!("{t} %, "))
        .unwrap_or_default();
    format!(
        "{} {} : voté {}, réalisé {}, disponible {} ({}{})",
        l.compte_numero,
        l.compte_libelle,
        euros(l.vote_centimes),
        euros(l.realise_centimes),
        euros(l.disponible_centimes),
        taux,
        libelle_niveau(&l.niveau)
    )
}

pub fn phrase_totaux_suivi(s: &SuiviBudgetDto) -> String {
    format!(
        "Charges : voté {}, réalisé {}. Produits : voté {}, réalisé {}.",
        euros(s.vote_charges_centimes),
        euros(s.realise_charges_centimes),
        euros(s.vote_produits_centimes),
        euros(s.realise_produits_centimes)
    )
}

pub fn composer_ligne_budget(
    compte: &str,
    montant: &str,
    commentaire: &str,
) -> Result<LigneBudgetBody, String> {
    let compte = compte.trim();
    if !(2..=10).contains(&compte.len()) || !compte.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Compte : le numéro d'un compte de charge (6…) ou de produit (7…).".into());
    }
    if !(compte.starts_with('6') || compte.starts_with('7')) {
        return Err("Seuls les comptes de charge (6) et de produit (7) se budgètent.".into());
    }
    // Un montant vide ou zéro retire la ligne.
    let m = if montant.trim().is_empty() {
        0
    } else {
        centimes_depuis_saisie(montant)?
    };
    let c = commentaire.trim();
    if c.chars().count() > 300 {
        return Err("Commentaire : 300 caractères au plus.".into());
    }
    Ok(LigneBudgetBody {
        compte_numero: compte.to_string(),
        montant_centimes: m,
        commentaire: (!c.is_empty()).then(|| c.to_string()),
    })
}

pub fn composer_vote(
    date: &str,
    instance: &str,
    deliberation: &str,
) -> Result<VoterBudgetBody, String> {
    let date_vote = chrono::NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date du vote obligatoire.".to_string())?;
    let instance = instance.trim();
    if instance.is_empty() || instance.chars().count() > 80 {
        return Err(
            "Instance : 1 à 80 caractères (par exemple « Conseil d'administration »).".into(),
        );
    }
    let d = deliberation.trim();
    if d.chars().count() > 80 {
        return Err("Référence de la délibération : 80 caractères au plus.".into());
    }
    Ok(VoterBudgetBody {
        date_vote,
        instance: instance.to_string(),
        deliberation_ref: (!d.is_empty()).then(|| d.to_string()),
    })
}

/// « 2,5 » ou « -3 » (%) vers des points de base ; vide vaut zéro.
pub fn composer_variation(charges: &str, produits: &str) -> Result<VariationBudgetBody, String> {
    let bp = |t: &str| -> Result<i32, String> {
        let t = t.trim().replace(',', ".");
        if t.is_empty() {
            return Ok(0);
        }
        match t.parse::<f64>() {
            Ok(v) if (-50.0..=100.0).contains(&v) => Ok((v * 100.0).round() as i32),
            _ => Err("La variation va de -50 % à +100 %.".to_string()),
        }
    };
    Ok(VariationBudgetBody {
        charges_bp: bp(charges)?,
        produits_bp: bp(produits)?,
    })
}

/// Simulation choisie, mois « AAAA-MM », mensualités et charges : au moins une source.
pub fn composer_proposition(
    simulation: &str,
    mois: &str,
    mensualites: &str,
    charges: &str,
) -> Result<PropositionBudgetBody, String> {
    let simulation_id = Uuid::parse_str(simulation.trim()).ok();
    let mois = mois.trim();
    let masse_mois = if mois.is_empty() {
        None
    } else {
        Some(
            chrono::NaiveDate::parse_from_str(&format!("{mois}-01"), "%Y-%m-%d")
                .map_err(|_| "Mois de paie attendu sous la forme AAAA-MM.".to_string())?,
        )
    };
    if simulation_id.is_none() && masse_mois.is_none() {
        return Err("Choisissez une simulation de tarifs, un mois de paie, ou les deux.".into());
    }
    let nombre = |t: &str, message: &str| -> Result<Option<i16>, String> {
        let t = t.trim();
        if t.is_empty() {
            return Ok(None);
        }
        t.parse().map(Some).map_err(|_| message.to_string())
    };
    Ok(PropositionBudgetBody {
        simulation_id,
        masse_mois,
        mensualites: nombre(mensualites, "Nombre de mensualités illisible.")?,
        charges_patronales_pour_cent: nombre(charges, "Taux de charges illisible.")?,
    })
}

#[component]
fn PreRemplir(budget: Uuid, ecriture: Ecriture) -> impl IntoView {
    let simulations = LocalResource::new(|| async { session::client().simulations().await });
    let simulation = RwSignal::new(String::new());
    let mois = RwSignal::new(String::new());
    let mensualites = RwSignal::new("12".to_string());
    let charges = RwSignal::new("42".to_string());
    let proposition = RwSignal::new(None::<(PropositionBudgetDto, Vec<RwSignal<bool>>)>);
    let erreur = RwSignal::new(None::<String>);
    // Proposer n'écrit rien : pas de `ecriture`, dont le succès recharge le budget et effacerait la proposition.
    let en_cours = RwSignal::new(false);
    view! {
        <details>
            <summary>"Pré-remplir depuis les tarifs et la paie"</summary>
            <p class="texte-attenue">"Les montants sont d'abord proposés. Seules les lignes cochées sont écrites au brouillon."</p>
            {move || match simulations.get() {
                Some(Ok(l)) if !l.is_empty() => {
                    let options: Vec<(String, String)> = std::iter::once((String::new(), "Aucune".to_string()))
                        .chain(l.iter().map(|s| (s.id.to_string(), format!("{} · {}", s.annee_scolaire, s.libelle))))
                        .collect();
                    view! { <Selection id="cg-prop-simulation" libelle="Simulation de tarifs" valeur=simulation options=options/> }.into_any()
                }
                Some(_) => view! { <p class="texte-attenue">"Aucune simulation de tarifs disponible."</p> }.into_any(),
                None => ().into_any(),
            }}
            <ChampTexte id="cg-prop-mois" libelle="Mois de paie de référence (AAAA-MM, facultatif)" valeur=mois/>
            <ChampTexte id="cg-prop-mensualites" libelle="Nombre de mensualités" valeur=mensualites/>
            <ChampTexte id="cg-prop-charges" libelle="Charges patronales en %" valeur=charges/>
            <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(move |_| {
                match composer_proposition(&simulation.get_untracked(), &mois.get_untracked(), &mensualites.get_untracked(), &charges.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        proposition.set(None);
                        en_cours.set(true);
                        spawn_local(async move {
                            match session::client().cg_budget_proposition(budget, &b).await {
                                Ok(p) => {
                                    let cases = p.lignes.iter().map(|_| RwSignal::new(true)).collect();
                                    proposition.try_set(Some((p, cases)));
                                }
                                Err(ApiError::Interdit(_)) if b.masse_mois.is_some() => {
                                    erreur.try_set(Some("La masse salariale demande un droit sur la paie : laissez le mois de paie vide, ou demandez à la direction.".into()));
                                }
                                Err(e) => {
                                    erreur.try_set(Some(message_echec(e)));
                                }
                            }
                            en_cours.try_set(false);
                        });
                    }
                }
            })>"Proposer les montants"</Bouton>
            {move || proposition.get().map(|(p, cases)| {
                let lignes = p.lignes.clone();
                let choix = cases.clone();
                view! {
                    <p role="status">{if p.lignes.is_empty() { "Rien à proposer." } else { "Montants proposés, rien n'est encore écrit." }}</p>
                    {p.avertissements.iter().map(|a| view! { <p class="texte-attenue">{a.clone()}</p> }).collect_view()}
                    {p.lignes.iter().zip(cases).enumerate().map(|(i, (l, case))| {
                        let texte = format!(
                            "{} {} : {} (aujourd'hui {}) · {}",
                            l.compte_numero, l.compte_libelle, euros(l.propose_centimes), euros(l.actuel_centimes), l.origine
                        );
                        view! { <Case id=format!("cg-prop-{i}") libelle=texte coche=case/> }
                    }).collect_view()}
                    {(!lignes.is_empty()).then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let gardees: Vec<LigneBudgetBody> = lignes.iter().zip(&choix)
                                .filter(|(_, c)| c.get_untracked())
                                .map(|(l, _)| LigneBudgetBody {
                                    compte_numero: l.compte_numero.clone(),
                                    montant_centimes: l.propose_centimes,
                                    commentaire: Some(l.origine.clone()),
                                })
                                .collect();
                            if gardees.is_empty() {
                                erreur.set(Some("Cochez au moins une ligne.".into()));
                                return;
                            }
                            erreur.set(None);
                            let b = LignesBudgetLotBody { lignes: gardees };
                            ecriture.lancer(async move {
                                session::client().cg_budget_lignes_lot(budget, &b).await?;
                                Ok("Lignes écrites au brouillon.".to_string())
                            })
                        })>"Écrire les lignes cochées"</Bouton>
                    })}
                }
            })}
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        </details>
    }
}

#[component]
pub fn Budget(exercice: RwSignal<String>, rev: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let budgets = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_budgets(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let suivi = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_budget_suivi(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let choisie = RwSignal::new(String::new());
    let detail = LocalResource::new(move || {
        let (v, _) = (choisie.get(), rev.get());
        async move {
            match Uuid::parse_str(&v) {
                Ok(id) => session::client().cg_budget(id).await.map(Some),
                Err(_) => Ok(None::<BudgetDetailDto>),
            }
        }
    });
    let libelle = RwSignal::new(String::new());
    let du_realise = RwSignal::new(false);
    let compte = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let commentaire = RwSignal::new(String::new());
    let date_vote = RwSignal::new(String::new());
    let instance = RwSignal::new(String::new());
    let deliberation = RwSignal::new(String::new());
    let var_charges = RwSignal::new(String::new());
    let var_produits = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cg-budget">
            <h2 id="cg-budget" class="vs-section-titre">"Budget"</h2>
            <p class="texte-attenue">"Un budget se prépare en brouillon, se propose à l'instance, puis se vote : la version votée est figée et devient le budget courant. Un changement en cours d'année passe par une décision modificative."</p>
            {move || moteur.get().a("budget.lire").then(|| view! {
                <h3>"Suivi du budget courant"</h3>
                {move || match suivi.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement du suivi…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/> }.into_any(),
                    Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                    Some(Ok(Some(s))) if s.budget.is_none() => view! { <p class="texte-attenue">"Aucun budget voté pour cet exercice : le suivi apparaît après le vote."</p> }.into_any(),
                    Some(Ok(Some(s))) => view! {
                        <p>{s.budget.as_ref().map(phrase_budget)}</p>
                        <p>{phrase_totaux_suivi(&s)}</p>
                        <ul class="voy-liste voy-liste--simple">
                            {s.lignes.iter().map(|l| view! { <li class="voy-ligne">{ligne_suivi(l)}</li> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
                <h3>"Versions"</h3>
                {move || match budgets.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des versions…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| budgets.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune version pour cet exercice."</p> }.into_any(),
                    Some(Ok(l)) => {
                        let options: Vec<(String, String)> = l.iter().map(|b| (b.id.to_string(), format!("Version {} · {}", b.version, libelle_etat_budget(&b.etat)))).collect();
                        view! {
                            <Selection id="cg-budget-version" libelle="Version à consulter" valeur=choisie options=options/>
                            <ul class="voy-liste voy-liste--simple">
                                {l.iter().map(|b| view! { <li class="voy-ligne">{phrase_budget(b)}</li> }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }}
                {move || match detail.get() {
                    Some(Ok(Some(d))) => {
                        let (id, etat) = (d.budget.id, d.budget.etat.clone());
                        let brouillon = etat == "brouillon";
                        let propose = etat == "propose";
                        let lien = RwSignal::new(None::<(String, String)>);
                        view! {
                            <h3>{format!("Lignes de la version {}", d.budget.version)}</h3>
                            <ul class="voy-liste voy-liste--simple">
                                {d.lignes.iter().map(|l| view! {
                                    <li class="voy-ligne">{format!("{} {} : {}{}", l.compte_numero, l.compte_libelle, euros(l.montant_centimes), l.commentaire.as_deref().map(|c| format!(" — {c}")).unwrap_or_default())}</li>
                                }).collect_view()}
                            </ul>
                            {moteur.get().a("budget.preparer").then(|| view! {
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        let f = session::client().cg_presentation_budget(id).await?;
                                        lien.set(Some((format!("data:application/pdf;base64,{}", f.contenu_base64), f.nom)));
                                        Ok("Document prêt.".to_string())
                                    })
                                })>"Préparer le document pour le conseil"</Bouton>
                                {move || lien.get().map(|(href, nom)| view! { <p><a href=href download=nom.clone()>{format!("Télécharger {nom}")}</a></p> })}
                            })}
                            {(brouillon && moteur.get().a("budget.preparer")).then(|| view! { <PreRemplir budget=id ecriture=ecriture/> })}
                            {(brouillon && moteur.get().a("budget.preparer")).then(|| view! {
                                <ChampTexte id="cg-budget-compte" libelle="Compte (6… ou 7…)" valeur=compte/>
                                <ChampTexte id="cg-budget-montant" libelle="Montant en euros (vide ou 0 : retire la ligne)" valeur=montant/>
                                <ChampTexte id="cg-budget-commentaire" libelle="Commentaire (facultatif)" valeur=commentaire/>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    match composer_ligne_budget(&compte.get_untracked(), &montant.get_untracked(), &commentaire.get_untracked()) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(b) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_budget_ligne(id, &b).await?;
                                                Ok("Ligne enregistrée.".to_string())
                                            })
                                        }
                                    }
                                })>"Enregistrer la ligne"</Bouton>
                                <ChampTexte id="cg-budget-var-charges" libelle="Scénario : variation des charges en %" valeur=var_charges/>
                                <ChampTexte id="cg-budget-var-produits" libelle="Scénario : variation des produits en %" valeur=var_produits/>
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    match composer_variation(&var_charges.get_untracked(), &var_produits.get_untracked()) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(b) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_varier_budget(id, &b).await?;
                                                Ok("Variation appliquée au brouillon.".to_string())
                                            })
                                        }
                                    }
                                })>"Appliquer la variation"</Bouton>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cg_budget_proposer(id).await?;
                                        Ok("Budget proposé à l'instance.".to_string())
                                    })
                                })>"Proposer à l'instance"</Bouton>
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cg_budget_supprimer(id).await?;
                                        Ok("Brouillon supprimé.".to_string())
                                    })
                                })>"Supprimer ce brouillon"</Bouton>
                            })}
                            {(propose && moteur.get().a("budget.preparer")).then(|| view! {
                                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        session::client().cg_budget_renvoyer(id).await?;
                                        Ok("Version renvoyée en brouillon.".to_string())
                                    })
                                })>"Renvoyer en brouillon"</Bouton>
                            })}
                            {(propose && moteur.get().a("budget.voter")).then(|| view! {
                                <ChampTexte id="cg-budget-date-vote" libelle="Date du vote" valeur=date_vote genre="date"/>
                                <ChampTexte id="cg-budget-instance" libelle="Instance (par exemple Conseil d'administration)" valeur=instance/>
                                <crate::modules::deliberations_organisme::DecisionsOrganisme/>
                                <ChampTexte id="cg-budget-deliberation" libelle="Référence de la délibération (facultatif)" valeur=deliberation/>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    match composer_vote(&date_vote.get_untracked(), &instance.get_untracked(), &deliberation.get_untracked()) {
                                        Err(m) => erreur.set(Some(m)),
                                        Ok(b) => {
                                            erreur.set(None);
                                            ecriture.lancer(async move {
                                                session::client().cg_budget_voter(id, &b).await?;
                                                Ok("Vote enregistré : la version est figée.".to_string())
                                            })
                                        }
                                    }
                                })>"Enregistrer le vote"</Bouton>
                            })}
                        }.into_any()
                    }
                    _ => ().into_any(),
                }}
                {move || moteur.get().a("budget.preparer").then(|| view! {
                    <h3>"Nouvelle version"</h3>
                    <p class="texte-attenue">"Sans budget voté : premier budget de l'exercice. Avec un budget voté : décision modificative, copiée de la dernière version votée."</p>
                    <ChampTexte id="cg-budget-libelle" libelle="Libellé" valeur=libelle/>
                    <Case id="cg-budget-realise" libelle="Partir du réalisé de l'exercice précédent (premier budget seulement)" coche=du_realise/>
                    <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let ex = exercice.get_untracked();
                        match Uuid::parse_str(&ex) {
                            Err(_) => erreur.set(Some("Choisissez un exercice.".into())),
                            Ok(id) => {
                                if libelle.get_untracked().trim().is_empty() {
                                    erreur.set(Some("Libellé obligatoire.".into()));
                                } else {
                                    erreur.set(None);
                                    let b = CreerBudgetBody {
                                        exercice_id: id,
                                        libelle: libelle.get_untracked().trim().to_string(),
                                        partir_du_realise_precedent: du_realise.get_untracked(),
                                    };
                                    ecriture.lancer(async move {
                                        session::client().cg_creer_budget(&b).await?;
                                        Ok("Version créée en brouillon.".to_string())
                                    })
                                }
                            }
                        }
                    })>"Créer la version"</Bouton>
                })}
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn version(etat: &str) -> BudgetDto {
        BudgetDto {
            id: Uuid::nil(),
            exercice_id: Uuid::nil(),
            version: 1,
            nature: "initial".into(),
            etat: etat.into(),
            libelle: "Budget".into(),
            date_vote: None,
            instance: None,
            deliberation_ref: None,
            total_charges_centimes: 100_000,
            total_produits_centimes: 16_000,
        }
    }

    #[test]
    fn phrase_d_une_version_votee_cite_l_instance() {
        let mut b = version("vote");
        b.date_vote = NaiveDate::from_ymd_opt(2026, 12, 9);
        b.instance = Some("Conseil d'administration".into());
        b.deliberation_ref = Some("CA-2026-12".into());
        let p = phrase_budget(&b);
        assert!(
            p.contains("voté le 09/12/2026 par Conseil d'administration (CA-2026-12)"),
            "{p}"
        );
        assert!(phrase_budget(&version("brouillon")).contains("brouillon"));
    }

    #[test]
    fn ligne_de_suivi_et_alertes() {
        let l = SuiviBudgetLigneDto {
            compte_numero: "706100".into(),
            compte_libelle: "Scolarité".into(),
            classe: 7,
            vote_centimes: 16_000,
            realise_centimes: 14_550,
            disponible_centimes: 1_450,
            taux_pour_cent: Some(90),
            niveau: "alerte_80".into(),
        };
        let s = ligne_suivi(&l);
        assert!(s.contains("90 %") && s.contains("80 % atteints"), "{s}");
        assert_eq!(libelle_niveau("depasse"), "budget dépassé");
        assert_eq!(libelle_niveau("hors_budget"), "hors budget");
        assert_eq!(libelle_niveau("ok"), "dans le budget");
    }

    #[test]
    fn composition_d_une_ligne() {
        let b = composer_ligne_budget(" 606100 ", "1 200,50", " fournitures ").unwrap();
        assert_eq!(
            (b.compte_numero.as_str(), b.montant_centimes),
            ("606100", 120_050)
        );
        assert_eq!(b.commentaire.as_deref(), Some("fournitures"));
        assert_eq!(
            composer_ligne_budget("706100", "", "")
                .unwrap()
                .montant_centimes,
            0
        );
        assert!(composer_ligne_budget("512000", "10", "").is_err());
        assert!(composer_ligne_budget("abc", "10", "").is_err());
        assert!(composer_ligne_budget("606100", "-5", "").is_err());
        assert!(composer_ligne_budget("606100", "12,345", "").is_err());
    }

    #[test]
    fn composition_d_une_proposition() {
        let p = composer_proposition("", "2026-09", "13", "").unwrap();
        assert_eq!(p.masse_mois, NaiveDate::from_ymd_opt(2026, 9, 1));
        assert_eq!(
            (p.mensualites, p.charges_patronales_pour_cent),
            (Some(13), None)
        );
        assert!(composer_proposition("", "", "12", "42").is_err());
        assert!(composer_proposition("", "09/2026", "", "").is_err());
    }

    #[test]
    fn composition_du_vote() {
        let v = composer_vote("2026-12-09", " Conseil d'administration ", "").unwrap();
        assert_eq!(v.instance, "Conseil d'administration");
        assert_eq!(v.deliberation_ref, None);
        assert!(composer_vote("", "CA", "").is_err());
        assert!(composer_vote("2026-12-09", "  ", "").is_err());
        assert!(composer_vote("2026-13-09", "CA", "").is_err());
    }
}
