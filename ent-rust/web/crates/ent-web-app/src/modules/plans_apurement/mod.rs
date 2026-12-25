//! Plans d'apurement et dossiers de recouvrement (socle 25, lots P6b et P6c) : comptabilité `/web/plans-apurement` (plans,
//! évaluation, dossiers de mise en demeure, médiation et injonction, tableau des impayés) et bloc « Mon plan de paiement » de
//! l'espace famille `/web/mes-prelevements`. Le serveur décide (droits, N3, signature par le seul payeur) ; rien n'est envoyé,
//! déposé ni révoqué sans une décision humaine, et la famille ne voit jamais le vocabulaire du recouvrement.

mod modele;

use ent_types::paiements_plans::{DossierDto, PlanDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use modele::{
    euros, foyers_sans_plan, jour_valide, libelle_dossier, libelle_nature, libelle_plan,
    libelle_plan_famille, modes_pour, nb_valide, ton_plan, ISSUES, NATURES_DOSSIER,
};

pub const ADRESSE_PLANS_APUREMENT: &str = "/web/plans-apurement";

fn echeancier(p: &PlanDto) -> impl IntoView {
    p.echeances
        .iter()
        .map(|e| {
            let manquee = e.manquee_le.is_some();
            view! {
                <li>{format!("{} : {}", e.date_echeance.format("%d/%m/%Y"), euros(e.montant_centimes))}
                    {manquee.then_some(" — non réglée")}</li>
            }
        })
        .collect_view()
}

// ── Famille ────────────────────────────────────────────────────────────────────────────────────────────────────

/// Bloc « Mon plan de paiement » : demander un plan, lire le texte exact, le signer (le payeur seul) ou le refuser.
#[component]
pub fn SectionPlanFamille() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let liste = LocalResource::new(move || {
        version.get();
        async { session::client().mes_plans().await }
    });
    let comptes = LocalResource::new(move || {
        version.get();
        async { session::client().finances_famille().await }
    });
    view! {
        <section class="pile" aria-labelledby="plan-famille">
            <h2 id="plan-famille" class="vs-section-titre">"Mon plan de paiement"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de votre plan…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let foyers: Vec<(String, String)> = comptes
                        .get()
                        .and_then(|r| r.ok())
                        .map(|e| e.comptes.into_iter().map(|c| (c.foyer_id.to_string(), c.foyer)).collect())
                        .unwrap_or_default();
                    // Un foyer qui a déjà un plan en cours ne peut pas en demander un second.
                    let foyers = foyers_sans_plan(foyers, &l);
                    view! {
                        {l.into_iter().map(|p| view! { <CartePlanFamille p=p ecriture=ecriture/> }).collect_view()}
                        <FormulaireDemandePlan foyers=foyers ecriture=ecriture/>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn FormulaireDemandePlan(foyers: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let foyer = RwSignal::new(foyers.first().map(|f| f.0.clone()).unwrap_or_default());
    let nb = RwSignal::new("6".to_string());
    let premiere = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    if foyers.is_empty() {
        return ().into_any();
    }
    let demander = move || {
        let Ok(f) = Uuid::parse_str(&foyer.get_untracked()) else {
            invalide.set(Some("Choisissez le foyer concerné.".into()));
            return;
        };
        let n = match nb_valide(&nb.get_untracked()) {
            Ok(n) => n,
            Err(m) => {
                invalide.set(Some(m.into()));
                return;
            }
        };
        let p = premiere.get_untracked();
        if !jour_valide(&p) {
            invalide.set(Some(
                "Indiquez la date de la première mensualité (AAAA-MM-JJ).".into(),
            ));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client().mon_plan_demander(f, n, p.trim()).await?;
            Ok(
                "Votre demande est transmise. Un plan vous sera proposé à lire et à signer."
                    .to_string(),
            )
        });
    };
    view! {
        <div class="pile carte">
            <p>"Vous avez du mal à régler en une fois ? Demandez un paiement en plusieurs mensualités : rien n'est engagé tant que vous n'avez pas signé."</p>
            <Selection id="plan-foyer".to_string() libelle="Foyer".to_string() valeur=foyer options=foyers/>
            <ChampTexte id="plan-nb".to_string() libelle="Nombre de mensualités (2 à 36)".to_string() valeur=nb requis=true/>
            <ChampTexte id="plan-premiere".to_string() libelle="Première mensualité (AAAA-MM-JJ)".to_string() valeur=premiere requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| demander())>"Demander un plan"</Bouton>
        </div>
    }
    .into_any()
}

#[component]
fn CartePlanFamille(p: PlanDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let sha = p.texte_sha256.clone();
    let a_signer = p.statut == "propose";
    let signer = {
        let sha = sha.clone();
        move || {
            let sha = sha.clone();
            ecriture.lancer(async move {
                session::client().mon_plan_signer(id, &sha).await?;
                Ok(
                    "Plan signé. Aucune relance tant que vous respectez les mensualités."
                        .to_string(),
                )
            });
        }
    };
    let refuser = move || {
        ecriture.lancer(async move {
            session::client().mon_plan_refuser(id).await?;
            Ok("Plan refusé.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Plan {}", p.numero)>
            <p><strong>{libelle_plan_famille(&p.statut)}</strong>{format!(" — {} — {} en {} mensualités", p.foyer, euros(p.total_centimes), p.nb_echeances)}</p>
            <ul>{echeancier(&p)}</ul>
            {a_signer.then(|| view! {
                <details>
                    <summary>"Lire le texte du plan"</summary>
                    <p style="white-space: pre-wrap">{p.texte.clone()}</p>
                </details>
                <p>"En signant, vous reconnaissez devoir ces sommes aux dates indiquées. Signez seulement après lecture."</p>
                <div class="rangee">
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| signer())>"Je signe ce plan"</Bouton>
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| refuser())>"Je refuse"</Bouton>
                </div>
            })}
        </div>
    }
}

// ── Comptabilité ───────────────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn PagePlansApurement() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let plans = LocalResource::new(move || {
        version.get();
        async { session::client().plans_apurement().await }
    });
    let dossiers = LocalResource::new(move || {
        version.get();
        async { session::client().dossiers_recouvrement().await }
    });
    let tableau = LocalResource::new(move || {
        version.get();
        async { session::client().tableau_impayes().await }
    });
    let evaluer = move |_| {
        ecriture.lancer(async move {
            let r = session::client().plans_evaluer().await?;
            Ok(format!(
                "Évaluation faite : {} échéance(s) manquée(s), {} révocation(s) à décider, {} plan(s) soldé(s).",
                r.echeances_manquees.len(),
                r.revocations_proposees.len(),
                r.termines.len()
            ))
        });
    };
    let purger = move |_| {
        ecriture.lancer(async move {
            let r = session::client().dossiers_purger().await?;
            Ok(format!(
                "{} dossier(s) purgé(s) après régularisation.",
                r.purges.len()
            ))
        });
    };
    view! {
        <Title text="Plans d'apurement et dossiers"/>
        <EnTetePage titre="Plans d'apurement et dossiers"
            sous_titre="Plans signés, mises en demeure, médiation, injonctions : rien ne part sans une décision humaine".to_string()/>
        <p><a href="/web/prelevements">"Retour aux prélèvements"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match plans.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <AccesRefuse message="Cet espace est réservé à la comptabilité."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plans.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <FormulairePlan ecriture=ecriture/>
                <div class="rangee">
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(evaluer)>"Évaluer les plans en cours"</Bouton>
                </div>
                <section class="pile" aria-labelledby="plans-liste">
                    <h2 id="plans-liste" class="vs-section-titre">"Plans"</h2>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucun plan" message="Proposez un plan sur le dû d'un foyer, ou attendez la demande d'une famille."/> }.into_any()
                    } else {
                        l.into_iter().map(|p| view! { <CartePlan p=p ecriture=ecriture/> }).collect_view().into_any()
                    }}
                </section>
            }.into_any(),
        }}
        <FormulaireDossier ecriture=ecriture/>
        {move || match dossiers.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des dossiers…"/> }.into_any(),
            Some(Err(_)) => ().into_any(),
            Some(Ok(l)) => view! {
                <section class="pile" aria-labelledby="dossiers-liste">
                    <h2 id="dossiers-liste" class="vs-section-titre">"Dossiers de recouvrement"</h2>
                    {if l.is_empty() {
                        view! { <EtatVide titre="Aucun dossier" message="Aucun dossier n'a été préparé."/> }.into_any()
                    } else {
                        l.into_iter().map(|d| view! { <CarteDossier d=d ecriture=ecriture/> }).collect_view().into_any()
                    }}
                    <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(purger)>"Purger les dossiers régularisés"</Bouton>
                </section>
            }.into_any(),
        }}
        {move || tableau.get().and_then(|r| r.ok()).map(|t| view! {
            <section class="pile" aria-labelledby="impayes-tableau">
                <h2 id="impayes-tableau" class="vs-section-titre">"Tableau des impayés"</h2>
                <p class="texte-attenue">{format!("Les tranches de moins de {} foyers sont masquées.", t.seuil_diffusion)}</p>
                {t.tranches.into_iter().map(|x| view! {
                    <p>{if x.masquee {
                        format!("{} : effectif trop faible pour être affiché", x.libelle)
                    } else {
                        format!("{} : {} foyer(s), {}", x.libelle, x.nb_foyers.unwrap_or(0), euros(x.total_centimes.unwrap_or(0)))
                    }}</p>
                }).collect_view()}
            </section>
        })}
    }
}

#[component]
fn FormulairePlan(ecriture: Ecriture) -> impl IntoView {
    let foyer = RwSignal::new(String::new());
    let nb = RwSignal::new("6".to_string());
    let premiere = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let proposer = move || {
        let Ok(f) = Uuid::parse_str(foyer.get_untracked().trim()) else {
            invalide.set(Some("Indiquez l'identifiant du foyer.".into()));
            return;
        };
        let n = match nb_valide(&nb.get_untracked()) {
            Ok(n) => n,
            Err(m) => {
                invalide.set(Some(m.into()));
                return;
            }
        };
        let p = premiere.get_untracked();
        if !jour_valide(&p) {
            invalide.set(Some("La première échéance est une date AAAA-MM-JJ.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            let r = session::client().plan_proposer(f, n, p.trim()).await?;
            Ok(format!(
                "Plan n° {} proposé : le payeur du foyer doit le signer.",
                r.numero
            ))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="plan-form">
            <h2 id="plan-form" class="vs-section-titre">"Proposer un plan d'apurement"</h2>
            <p>"Le plan porte sur le dû actuel du foyer, réparti en mensualités. Signé, il suspend les relances et vaut reconnaissance de dette."</p>
            <ChampTexte id="plan-foyer-id".to_string() libelle="Identifiant du foyer".to_string() valeur=foyer requis=true/>
            <ChampTexte id="plan-nb-c".to_string() libelle="Nombre de mensualités (2 à 36)".to_string() valeur=nb requis=true/>
            <ChampTexte id="plan-premiere-c".to_string() libelle="Première mensualité (AAAA-MM-JJ)".to_string() valeur=premiere requis=true/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| proposer())>"Proposer le plan"</Bouton>
        </section>
    }
}

#[component]
fn CartePlan(p: PlanDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let motif = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let demande = p.statut == "demande";
    let decision = p.statut == "revocation_proposee";
    let agir = move |revoquer: bool| {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some("Un motif est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            if revoquer {
                session::client().plan_revoquer(id, m.trim()).await?;
                Ok("Plan révoqué.".to_string())
            } else {
                session::client().plan_maintenir(id, m.trim()).await?;
                Ok("Plan maintenu.".to_string())
            }
        });
    };
    let retenir = move || {
        ecriture.lancer(async move {
            session::client().plan_retenir(id).await?;
            Ok("Demande retenue : le plan est proposé au payeur.".to_string())
        });
    };
    let refuser = move || {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some("Un motif de refus est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client().plan_refuser(id, m.trim()).await?;
            Ok("Demande refusée.".to_string())
        });
    };
    view! {
        <div class="pile carte" role="group" aria-label=format!("Plan {}", p.numero)>
            <p><strong>{format!("Plan n° {} — {}", p.numero, p.foyer)}</strong>" "
                <Badge libelle=libelle_plan(&p.statut).to_string() ton=ton_plan(&p.statut)/>
                {format!(" {} en {} mensualités", euros(p.total_centimes), p.nb_echeances)}</p>
            <ul>{echeancier(&p)}</ul>
            {(demande || decision).then(|| view! {
                <ChampTexte id=format!("plan-motif-{id}") libelle="Motif".to_string() valeur=motif/>
                {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="rangee">
                    {demande.then(|| view! {
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| retenir())>"Retenir la demande"</Bouton>
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| refuser())>"Refuser"</Bouton>
                    })}
                    {decision.then(|| view! {
                        <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| agir(false))>"Maintenir le plan"</Bouton>
                        <Bouton variante=Variante::Danger desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| agir(true))>"Révoquer le plan"</Bouton>
                    })}
                </div>
            })}
        </div>
    }
}

#[component]
fn FormulaireDossier(ecriture: Ecriture) -> impl IntoView {
    let foyer = RwSignal::new(String::new());
    let nature = RwSignal::new("mise_en_demeure".to_string());
    let pieces = RwSignal::new(String::new());
    let note = RwSignal::new(String::new());
    let invalide = RwSignal::new(None::<String>);
    let preparer = move || {
        let Ok(f) = Uuid::parse_str(foyer.get_untracked().trim()) else {
            invalide.set(Some("Indiquez l'identifiant du foyer.".into()));
            return;
        };
        let (n, p, o) = (
            nature.get_untracked(),
            pieces.get_untracked(),
            note.get_untracked(),
        );
        invalide.set(None);
        ecriture.lancer(async move {
            let r = session::client()
                .dossier_preparer(
                    f,
                    &n,
                    Some(p.trim()).filter(|s| !s.is_empty()),
                    Some(o.trim()).filter(|s| !s.is_empty()),
                )
                .await?;
            Ok(format!(
                "Dossier n° {} préparé : la direction doit le décider.",
                r.numero
            ))
        });
    };
    view! {
        <section class="pile carte" aria-labelledby="dossier-form">
            <h2 id="dossier-form" class="vs-section-titre">"Préparer un dossier"</h2>
            <p>"Le dossier est préparé ici ; il ne part jamais seul. La direction décide, puis une personne envoie ou dépose."</p>
            <ChampTexte id="dos-foyer".to_string() libelle="Identifiant du foyer".to_string() valeur=foyer requis=true/>
            <Selection id="dos-nature".to_string() libelle="Nature".to_string() valeur=nature
                options=NATURES_DOSSIER.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
            <ChampTexte id="dos-pieces".to_string() libelle="Pièces jointes (liste)".to_string() valeur=pieces/>
            <ChampTexte id="dos-note".to_string() libelle="Note".to_string() valeur=note/>
            {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| preparer())>"Préparer le dossier"</Bouton>
        </section>
    }
}

#[component]
fn CarteDossier(d: DossierDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.id;
    let motif = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let mode = RwSignal::new(
        modes_pour(&d.nature)
            .first()
            .map(|m| m.0.clone())
            .unwrap_or_default(),
    );
    let issue = RwSignal::new("regularise".to_string());
    let invalide = RwSignal::new(None::<String>);
    let statut = d.statut.clone();
    let decider = move || {
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            invalide.set(Some("Un motif de décision est obligatoire.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client().dossier_decider(id, m.trim()).await?;
            Ok("Dossier décidé : une personne doit maintenant l'envoyer.".to_string())
        });
    };
    let envoyer = move || {
        let (m, r) = (mode.get_untracked(), reference.get_untracked());
        if r.trim().is_empty() {
            invalide.set(Some("Indiquez la référence d'envoi ou de dépôt.".into()));
            return;
        }
        invalide.set(None);
        ecriture.lancer(async move {
            session::client().dossier_envoyer(id, &m, r.trim()).await?;
            Ok("Envoi constaté.".to_string())
        });
    };
    let clore = move || {
        let i = issue.get_untracked();
        ecriture.lancer(async move {
            session::client().dossier_clore(id, &i).await?;
            Ok("Dossier clos.".to_string())
        });
    };
    let options_mode: Vec<(String, String)> = modes_pour(&d.nature);
    let ouvert = d.statut != "clos";
    view! {
        <div class="pile carte" role="group" aria-label=format!("Dossier {}", d.numero)>
            <p><strong>{format!("Dossier n° {} — {} — {}", d.numero, libelle_nature(&d.nature), d.foyer)}</strong>" "
                <Badge libelle=libelle_dossier(&d.statut).to_string() ton=ton_dossier(&d.statut)/>
                {format!(" dû : {}", euros(d.montant_du_centimes))}</p>
            {d.purge.then(|| view! { <p class="texte-attenue">"Textes effacés après régularisation."</p> })}
            {d.pieces.clone().map(|p| view! { <p class="texte-attenue">{format!("Pièces : {p}")}</p> })}
            {d.reference_envoi.clone().map(|r| view! { <p class="texte-attenue">{format!("Référence : {r}")}</p> })}
            {ouvert.then(|| view! {
                {(statut == "prepare").then(|| view! {
                    <ChampTexte id=format!("dos-motif-{id}") libelle="Motif de la décision (direction)".to_string() valeur=motif/>
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| decider())>"Décider l'envoi"</Bouton>
                })}
                {(statut == "decide").then(|| view! {
                    <Selection id=format!("dos-mode-{id}") libelle="Mode".to_string() valeur=mode options=options_mode.clone()/>
                    <ChampTexte id=format!("dos-ref-{id}") libelle="Référence (suivi, récépissé)".to_string() valeur=reference/>
                    <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get())
                        on_click=Callback::new(move |_| envoyer())>"Constater l'envoi"</Bouton>
                })}
                <Selection id=format!("dos-issue-{id}") libelle="Issue".to_string() valeur=issue
                    options=ISSUES.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                <Bouton variante=Variante::Secondaire desactive=Signal::derive(move || ecriture.en_cours.get())
                    on_click=Callback::new(move |_| clore())>"Clore le dossier"</Bouton>
                {move || invalide.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            })}
        </div>
    }
}

fn ton_dossier(s: &str) -> ent_web_ui::TonEtat {
    use ent_web_ui::TonEtat;
    match s {
        "prepare" => TonEtat::Avertissement,
        "decide" | "envoye" | "depose" => TonEtat::Info,
        "clos" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}
