//! Sections BTS de `/web/postbac` (lot PBA3-b) : tableau de bord, crédits par épreuve et attestation descriptive, contrôle des stages,
//! pondération 1,25 des services ; page « Mon BTS » de l'étudiant (`/web/postbac/mon-bts`, lecture seule).
//!
//! Le serveur juge les droits (`postbac.bts`, `postbac.credits`) et toutes les règles : crédits copiés du référentiel (jamais saisis),
//! décision humaine, pièce du relevé officiel, date de consultation du conseil de classe. L'écran affiche et relaie. Une unité validée
//! avec sa pièce et l'attribution du diplôme passent par l'API (pas de téléversement de pièce dans cet écran) ; ici : attribuer un crédit
//! **proposé** par un bénéfice valide, le retirer avec motif, délivrer l'attestation. Aucune note de CCF n'est affichée (S-5106).

use chrono::NaiveDate;
use ent_web_api::{
    lien_attestation_bts, lien_releve_notes_postbac, ApiError, AttestationBts, CandidatureMonBts, CreditBts, MonBts,
    ReferencesPostbac, StageControleBts, TuileBts,
};
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::bts::{libelle_mode, libelle_voie};
use super::etiquette;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_MON_BTS: &str = "/web/postbac/mon-bts";

/// Heures en dixièmes (jamais de flottant) : « 12,5 h ».
pub fn heures_texte(dixiemes: i64) -> String {
    format!("{},{} h", dixiemes / 10, dixiemes.rem_euclid(10))
}

pub fn libelle_alerte_stage(code: &str) -> &'static str {
    match code {
        "sous_le_minimum" => "Sous le minimum du référentiel",
        "gratification" => "Gratification obligatoire (plus de 2 mois)",
        "plafond" => "Plafond de 6 mois dépassé chez un même organisme",
        "sans_objet" => "Sans objet : la période en entreprise en tient lieu",
        _ => "Alerte",
    }
}

pub fn ton_alerte_stage(code: &str) -> TonEtat {
    match code {
        "plafond" => TonEtat::Mal,
        "sans_objet" => TonEtat::Neutre,
        _ => TonEtat::Avertissement,
    }
}

pub fn libelle_fondement(f: &str) -> &'static str {
    match f {
        "unite_validee" => "Unité validée (relevé officiel)",
        "benefice" => "Bénéfice de note",
        "diplome" => "Diplôme obtenu",
        "retrait" => "Retiré",
        _ => "—",
    }
}

/// État d'une épreuve pour l'affichage : (libellé, ton). Une proposition n'est jamais présentée comme acquise.
pub fn etat_credit(c: &CreditBts) -> (&'static str, TonEtat) {
    match c.acquis {
        Some(true) => ("Acquis", TonEtat::Ok),
        Some(false) => ("Retiré", TonEtat::Mal),
        None if c.facultative => ("Facultative", TonEtat::Neutre),
        None if c.propose => ("Proposé (bénéfice valide)", TonEtat::Info),
        None => ("Non décidé", TonEtat::Neutre),
    }
}

/// Crédits d'une épreuve : « 70 crédits », ou « — » pour une épreuve facultative qui n'en porte aucun.
pub fn texte_credits(c: &CreditBts) -> String {
    if c.facultative {
        "—".to_string()
    } else {
        format!("{} crédits", c.credits)
    }
}

#[component]
pub fn SectionsBtsSuivi(unite: Uuid, refs: ReferencesPostbac) -> impl IntoView {
    let annee = refs.annee_courante_id;
    view! {
        <Tableau/>
        <Credits unite=unite/>
        <Stages unite=unite/>
        {annee.map(|a| view! { <Ponderation annee=a/> })}
    }
}

#[component]
fn Tableau() -> impl IntoView {
    let tuiles = LocalResource::new(|| async { session::client().bts_tableau().await });
    view! {
        <section class="fgc-section" aria-labelledby="bts-tab">
            <h2 id="bts-tab" class="vs-section-titre">"À suivre"</h2>
            {move || match tuiles.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tuiles.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul>{l.into_iter().map(|t: TuileBts| {
                        let ton = if t.nombre > 0 { TonEtat::Avertissement } else { TonEtat::Ok };
                        view! { <li>{t.libelle}" : "<Badge libelle=t.nombre.to_string() ton=ton/></li> }
                    }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Credits(unite: Uuid) -> impl IntoView {
    let referentiels =
        LocalResource::new(move || async move { session::client().bts_referentiels(unite).await });
    let etudiants =
        LocalResource::new(move || async move { session::client().postbac_etudiants(unite).await });
    let choix_ref = RwSignal::new(String::new());
    let choix_etu = RwSignal::new(String::new());
    view! {
        <section class="fgc-section" aria-labelledby="bts-cre">
            <h2 id="bts-cre" class="vs-section-titre">"Crédits et attestations"</h2>
            <p>"Les crédits d'une épreuve sont ceux du référentiel et se décident à la main : une note de CCF n'en propose jamais."</p>
            {move || match referentiels.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Le droit de décider les crédits est réservé au chef d'établissement ou à son délégué."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiels.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let o: Vec<(String, String)> = l.iter().filter(|r| r.etat != "brouillon").map(|r| (r.id.to_string(), format!("{} v{}", r.specialite_code, r.version))).collect();
                    if o.is_empty() {
                        return view! { <EtatVide titre="Aucun référentiel publié" message="Les crédits se décident sur un référentiel publié."/> }.into_any();
                    }
                    view! {
                        <Selection id="bts-cre-ref" libelle="Référentiel" valeur=choix_ref options=o/>
                        {move || choix_ref.get().parse::<Uuid>().ok().map(|r| view! { <Candidats referentiel=r etudiants=etudiants choix=choix_etu/> })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Candidats(
    referentiel: Uuid,
    etudiants: LocalResource<Result<Vec<ent_web_api::Choix>, ApiError>>,
    choix: RwSignal<String>,
) -> impl IntoView {
    let candidats =
        LocalResource::new(
            move || async move { session::client().bts_candidats(referentiel).await },
        );
    view! {
        {move || match (candidats.get(), etudiants.get()) {
            (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| candidats.refetch())/> }.into_any(),
            (Some(Ok(c)), Some(Ok(e))) => {
                let o: Vec<(String, String)> = c.iter().filter(|x| x.etat == "actif").map(|x| (x.eleve_id.to_string(), format!("{} (session {})", etiquette(&e, x.eleve_id), x.session))).collect();
                if o.is_empty() {
                    return view! { <EtatVide titre="Aucun candidat" message="Les candidats de la spécialité se créent depuis la classe."/> }.into_any();
                }
                view! {
                    <Selection id="bts-cre-etu" libelle="Étudiant" valeur=choix options=o/>
                    {move || choix.get().parse::<Uuid>().ok().map(|eleve| view! { <CreditsEtudiant eleve=eleve referentiel=referentiel/> })}
                }.into_any()
            }
            _ => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
        }}
    }
}

#[component]
fn CreditsEtudiant(eleve: Uuid, referentiel: Uuid) -> impl IntoView {
    let credits = LocalResource::new(move || async move {
        session::client().bts_credits(eleve, referentiel).await
    });
    let attestations =
        LocalResource::new(move || async move { session::client().bts_attestations(eleve).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        credits.refetch();
        attestations.refetch();
    }));
    let motif = RwSignal::new(String::new());
    let conseil = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let delivrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(d) = conseil.get_untracked().trim().parse::<NaiveDate>() else {
            erreur.set(Some(
                "Date de consultation du conseil de classe : AAAA-MM-JJ.".to_string(),
            ));
            return;
        };
        erreur.set(None);
        ecr.lancer(async move {
            let a = session::client()
                .bts_delivrer_attestation(eleve, referentiel, d)
                .await?;
            Ok(format!(
                "Attestation délivrée : {} crédits.",
                a.total_credits
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        {move || match credits.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des crédits…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| credits.refetch())/> }.into_any(),
            Some(Ok(v)) => view! {
                <p>{format!("{} / {} crédits acquis", v.total_acquis, v.total_possible)}</p>
                <table class="ui-table">
                    <caption class="ui-sr">"Crédits par épreuve"</caption>
                    <thead><tr><th scope="col">"Épreuve"</th><th scope="col">"Crédits"</th><th scope="col">"État"</th><th scope="col">"Actions"</th></tr></thead>
                    <tbody>{v.lignes.into_iter().map(|c| {
                        let (lib, ton) = etat_credit(&c);
                        let epreuve = c.epreuve_id;
                        let acquis = c.acquis == Some(true);
                        let proposable = c.propose && !acquis;
                        let fondement = c.fondement.clone().filter(|_| c.acquis.is_some());
                        view! {
                            <tr>
                                <th scope="row">{format!("{} · {}", c.code, c.libelle)}</th>
                                <td>{texte_credits(&c)}</td>
                                <td><Badge libelle=lib ton=ton/>{fondement.map(|f| format!(" {}", libelle_fondement(&f)))}</td>
                                <td>
                                    {proposable.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                            ecr.lancer(async move {
                                                session::client().bts_decider_credit(eleve, referentiel, epreuve, true, "").await?;
                                                Ok("Crédits attribués.".to_string())
                                            });
                                        })>"Attribuer (bénéfice)"</Bouton>
                                    })}
                                    {acquis.then(|| view! {
                                        <Bouton variante=Variante::Danger en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                                            let m = motif.get_untracked();
                                            if m.trim().is_empty() {
                                                erreur.set(Some("Le motif est obligatoire pour retirer des crédits.".to_string()));
                                                return;
                                            }
                                            erreur.set(None);
                                            ecr.lancer(async move {
                                                session::client().bts_decider_credit(eleve, referentiel, epreuve, false, &m).await?;
                                                Ok("Crédits retirés.".to_string())
                                            });
                                        })>"Retirer"</Bouton>
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}</tbody>
                </table>
            }.into_any(),
        }}
        <ChampTexte id="bts-cre-motif" libelle="Motif d'un retrait" valeur=motif aide="Obligatoire pour retirer des crédits (par exemple une unité annulée après fraude)."/>
        <form class="fgc-formulaire" on:submit=delivrer novalidate=true>
            <ChampTexte id="bts-att-date" libelle="Conseil de classe consulté le" valeur=conseil requis=true aide="AAAA-MM-JJ. L'attestation est délivrée par le chef d'établissement après consultation du conseil de classe."/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecr.en_cours>"Délivrer l'attestation descriptive"</Bouton>
            </div>
        </form>
        {move || match attestations.get() {
            Some(Ok(l)) if !l.is_empty() => view! { <ListeAttestations attestations=l/> }.into_any(),
            _ => ().into_any(),
        }}
        <RelevesNotes eleve=eleve/>
    }
}

/// Relevés de notes (PDF) par période de notes : moyennes, évaluations publiées et, en CPGE, colles. Le serveur juge le droit.
#[component]
pub fn RelevesNotes(eleve: Uuid) -> impl IntoView {
    let periodes = LocalResource::new(move || async move { session::client().periodes_notes().await });
    view! {
        {move || match periodes.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="fgc-section" aria-labelledby="rel-notes">
                    <h3 id="rel-notes">"Relevés de notes"</h3>
                    <ul>{l.into_iter().map(|p| view! {
                        <li>
                            {format!("{} ", p.libelle)}
                            <a class="ui-bouton ui-bouton-secondaire" download="releve-notes.pdf" href=lien_releve_notes_postbac(eleve, p.id)>"Télécharger le relevé (PDF)"</a>
                        </li>
                    }).collect_view()}</ul>
                </section>
            }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn ListeAttestations(attestations: Vec<AttestationBts>) -> impl IntoView {
    view! {
        <h3>"Attestations délivrées"</h3>
        <ul>{attestations.into_iter().map(|a| view! {
            <li>
                {format!("{} crédits · conseil du {} ", a.total_credits, a.conseil_consulte_le.format("%d/%m/%Y"))}
                {a.remplacee.then(|| view! { <Badge libelle="Remplacée" ton=TonEtat::Neutre/> })}
                " "<a class="ui-bouton ui-bouton-secondaire" download="attestation-bts.pdf" href=lien_attestation_bts(a.id)>"Télécharger le PDF"</a>
            </li>
        }).collect_view()}</ul>
    }
}

#[component]
fn Stages(unite: Uuid) -> impl IntoView {
    let classes =
        LocalResource::new(move || async move { session::client().bts_classes(unite).await });
    let choisi = RwSignal::new(String::new());
    view! {
        <section class="fgc-section" aria-labelledby="bts-stg">
            <h2 id="bts-stg" class="vs-section-titre">"Stages"</h2>
            <p>"Contrôle en lecture : jours ouvrés planifiés (dispositif « stage de BTS ») face à l'exigence du référentiel. Le montant d'une gratification n'est jamais calculé ici."</p>
            {move || match classes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune classe rattachée" message="Rattachez une classe de BTS à son référentiel."/> }.into_any(),
                Some(Ok(l)) => {
                    let o: Vec<(String, String)> = l.iter().map(|c| (c.id.to_string(), format!("{} (année {})", c.classe_libelle, c.annee_formation))).collect();
                    view! {
                        <Selection id="bts-stg-classe" libelle="Classe" valeur=choisi options=o/>
                        {move || choisi.get().parse::<Uuid>().ok().map(|c| view! { <ControleStages classe=c/> })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn ControleStages(classe: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().bts_stages_controle(classe).await },
        );
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du contrôle…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun étudiant" message="Aucun étudiant n'est inscrit dans cette classe à ce jour."/> }.into_any(),
            Some(Ok(l)) => view! {
                <table class="ui-table">
                    <caption class="ui-sr">"Contrôle des stages par étudiant"</caption>
                    <thead><tr><th scope="col">"Étudiant"</th><th scope="col">"Voie"</th><th scope="col">"Jours planifiés"</th><th scope="col">"Exigence"</th><th scope="col">"Alertes"</th></tr></thead>
                    <tbody>{l.into_iter().map(|s: StageControleBts| view! {
                        <tr>
                            <th scope="row">{format!("{} {}", s.prenom, s.nom)}</th>
                            <td>{libelle_voie(&s.voie)}</td>
                            <td>{s.jours_planifies}</td>
                            <td>{if s.semaines_min > 0 { format!("{} semaines ({} jours)", s.semaines_min, s.jours_min) } else { "—".to_string() }}</td>
                            <td>{if s.alertes.is_empty() { view! { <Badge libelle="Conforme" ton=TonEtat::Ok/> }.into_any() } else {
                                s.alertes.iter().map(|a| view! { <Badge libelle=libelle_alerte_stage(a) ton=ton_alerte_stage(a)/>" " }).collect_view().into_any()
                            }}</td>
                        </tr>
                    }).collect_view()}</tbody>
                </table>
            }.into_any(),
        }}
    }
}

#[component]
fn Ponderation(annee: Uuid) -> impl IntoView {
    let p =
        LocalResource::new(move || async move { session::client().bts_ponderation(annee).await });
    view! {
        <section class="fgc-section" aria-labelledby="bts-pon">
            <h2 id="bts-pon" class="vs-section-titre">"Pondération des services en BTS"</h2>
            {move || match p.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| p.refetch())/> }.into_any(),
                Some(Ok(v)) if v.lignes.is_empty() => view! { <EtatVide titre="Aucun service en BTS" message="Aucune intervention en cours sur une classe ou un groupe de BTS."/> }.into_any(),
                Some(Ok(v)) => view! {
                    <p>{format!("Affichage seulement, coefficient {},{:02} ({}). Aucun envoi vers la paie.", v.coefficient_centiemes / 100, v.coefficient_centiemes % 100, v.source)}</p>
                    <table class="ui-table">
                        <caption class="ui-sr">"Heures hebdomadaires en BTS et heures pondérées"</caption>
                        <thead><tr><th scope="col">"Enseignant"</th><th scope="col">"Heures en BTS"</th><th scope="col">"Heures pondérées"</th></tr></thead>
                        <tbody>{v.lignes.iter().map(|l| view! {
                            <tr><th scope="row">{format!("{} {}", l.prenom.clone().unwrap_or_default(), l.nom)}</th><td>{heures_texte(l.heures_dixiemes)}</td><td>{heures_texte(l.ponderees_dixiemes)}</td></tr>
                        }).collect_view()}</tbody>
                        <tfoot><tr><th scope="row">"Total"</th><td>{heures_texte(v.total_dixiemes)}</td><td>{heures_texte(v.total_ponderees_dixiemes)}</td></tr></tfoot>
                    </table>
                }.into_any(),
            }}
        </section>
    }
}

// ───────────────────────────── « Mon BTS » ─────────────────────────────

/// `/web/postbac/mon-bts` : ce que voit l'étudiant de BTS (lecture seule). Aucune note de CCF avant le jury, seulement les **dates**.
#[component]
pub fn PageMonBts() -> impl IntoView {
    let moi = LocalResource::new(|| async { session::client().bts_moi().await });
    view! {
        <Title text="Mon BTS"/>
        <EnTetePage
            surtitre="Études".to_string()
            titre="Mon BTS".to_string()
            sous_titre="Votre spécialité, vos modes d'épreuve, vos dates de CCF, vos crédits et vos stages.".to_string()
        />
        {move || match moi.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) | Some(Err(ApiError::Introuvable(_))) => view! { <AccesRefuse message="Cette page est réservée aux étudiants de BTS."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| moi.refetch())/> }.into_any(),
            Some(Ok(v)) => view! { <ContenuMonBts vue=v/> }.into_any(),
        }}
    }
}

#[component]
fn ContenuMonBts(vue: MonBts) -> impl IntoView {
    let eleve = vue.eleve_id;
    view! {
        {vue.candidatures.into_iter().map(|c| view! { <Candidature c=c/> }).collect_view()}
        {(!vue.benefices.is_empty()).then(|| view! {
            <section class="fgc-section" aria-labelledby="mb-ben">
                <h2 id="mb-ben" class="vs-section-titre">"Bénéfices de note"</h2>
                <ul>{vue.benefices.into_iter().map(|b| view! {
                    <li>{format!("{} : valable jusqu'à la session {}", b.epreuve_code, b.valable_jusqu_session)}{b.renonce.then_some(" · renoncé")}</li>
                }).collect_view()}</ul>
            </section>
        })}
        {(!vue.stages.is_empty()).then(|| view! {
            <section class="fgc-section" aria-labelledby="mb-stg">
                <h2 id="mb-stg" class="vs-section-titre">"Mes stages"</h2>
                <ul>{vue.stages.into_iter().map(|s| view! {
                    <li>{format!("{} : du {} au {}", s.libelle, s.du.format("%d/%m/%Y"), s.au.format("%d/%m/%Y"))}</li>
                }).collect_view()}</ul>
            </section>
        })}
        {(!vue.attestations.is_empty()).then(|| view! {
            <section class="fgc-section" aria-labelledby="mb-att">
                <h2 id="mb-att" class="vs-section-titre">"Mes attestations"</h2>
                <ListeAttestations attestations=vue.attestations/>
            </section>
        })}
        <RelevesNotes eleve=eleve/>
    }
}

#[component]
fn Candidature(c: CandidatureMonBts) -> impl IntoView {
    let titre = format!("BTS {} — {}", c.specialite_code, c.libelle);
    let entete = format!(
        "Session {} · {} · forme {}",
        c.session,
        libelle_voie(&c.voie),
        if c.forme == "progressive" {
            "progressive"
        } else {
            "globale"
        }
    );
    let total = format!("{} / 120 crédits décidés", c.total_credits);
    view! {
        <section class="fgc-section">
            <h2 class="vs-section-titre">{titre}</h2>
            <p>{entete}</p>
            <h3>"Mode d'épreuve"</h3>
            {if c.modes.is_empty() {
                view! { <p>"Les modes d'épreuve ne sont pas encore arrêtés."</p> }.into_any()
            } else {
                view! { <ul>{c.modes.iter().map(|m| view! { <li>{format!("{} : {}", m.epreuve_code, libelle_mode(&m.mode))}</li> }).collect_view()}</ul> }.into_any()
            }}
            {(!c.ccf_a_venir.is_empty()).then(|| view! {
                <h3>"Prochaines situations de CCF"</h3>
                <ul>{c.ccf_a_venir.iter().map(|x| view! {
                    <li>{format!("{} · {} : {}", x.epreuve_code, x.libelle, super::modele::heure_paris(x.prevue_le))}</li>
                }).collect_view()}</ul>
            })}
            <h3>"Crédits"</h3>
            <p>{total}</p>
            <ul>{c.credits.iter().map(|l| {
                let (lib, ton) = etat_credit(l);
                view! { <li>{format!("{} · {} ", l.code, l.libelle)}<Badge libelle=lib ton=ton/></li> }
            }).collect_view()}</ul>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn credit(acquis: Option<bool>, propose: bool, facultative: bool) -> CreditBts {
        CreditBts {
            epreuve_id: Uuid::nil(),
            code: "E1".into(),
            unite_code: "U1".into(),
            libelle: "x".into(),
            coefficient_centiemes: 200,
            credits: if facultative { 0 } else { 70 },
            facultative,
            acquis,
            fondement: None,
            version: None,
            motif: None,
            propose,
        }
    }

    #[test]
    fn les_heures_s_affichent_sans_flottant() {
        assert_eq!(heures_texte(125), "12,5 h");
        assert_eq!(heures_texte(0), "0,0 h");
        assert_eq!(heures_texte(100), "10,0 h");
    }

    #[test]
    fn une_proposition_n_est_jamais_presentee_comme_acquise() {
        assert_eq!(
            etat_credit(&credit(None, true, false)).0,
            "Proposé (bénéfice valide)"
        );
        assert_eq!(etat_credit(&credit(Some(true), true, false)).0, "Acquis");
        assert_eq!(etat_credit(&credit(Some(false), false, false)).0, "Retiré");
        assert_eq!(etat_credit(&credit(None, false, true)).0, "Facultative");
        assert_eq!(etat_credit(&credit(None, false, false)).0, "Non décidé");
    }

    #[test]
    fn une_epreuve_facultative_ne_porte_aucun_credit() {
        assert_eq!(texte_credits(&credit(None, false, true)), "—");
        assert_eq!(texte_credits(&credit(None, false, false)), "70 crédits");
    }

    #[test]
    fn les_alertes_de_stage_ont_un_libelle_lisible() {
        assert!(libelle_alerte_stage("gratification").contains("2 mois"));
        assert!(libelle_alerte_stage("plafond").contains("6 mois"));
        assert_eq!(ton_alerte_stage("plafond"), TonEtat::Mal);
        assert_eq!(ton_alerte_stage("sans_objet"), TonEtat::Neutre);
        assert_eq!(libelle_alerte_stage("?"), "Alerte");
    }

    #[test]
    fn le_fondement_inconnu_ne_plante_pas() {
        assert_eq!(libelle_fondement("benefice"), "Bénéfice de note");
        assert_eq!(libelle_fondement("?"), "—");
    }
}
