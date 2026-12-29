//! Ce qui est dû aux organismes après un calcul validé : préparer, faire valider par une autre personne, constater, comptabiliser.

use ent_types::paie_complements::*;
use ent_types::paie_virements::FichierNetsDto;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::{date_saisie, jour};
use crate::modules::finances::modele::lien_telechargement;
use crate::modules::paie_virements::modele::euros;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_famille(f: &str) -> &'static str {
    match f {
        "urssaf" => "URSSAF",
        "retraite" => "Retraite complémentaire",
        "prevoyance" => "Prévoyance",
        "mutuelle" => "Complémentaire santé",
        "pas" => "Prélèvement à la source",
        _ => "Organisme",
    }
}

fn libelle_etat(e: &str) -> &'static str {
    match e {
        "prepare" => "à valider",
        "valide" => "validé, à payer",
        "paye" => "payé",
        _ => "annulé",
    }
}

#[component]
pub fn PageOrganismesPaie() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Paiement des organismes"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Paiement des organismes".to_string()
            sous_titre="URSSAF, retraite, prévoyance, santé et prélèvement à la source : montants lus aux bulletins validés.".to_string()
        />
        {move || {
            if droits.get().personnel && moteur.get().a("paie.payer") {
                view! { <Contenu/> }.into_any()
            } else {
                view! { <AccesRefuse message="Cette page est réservée à qui paie les salaires."/> }.into_any()
            }
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let fichier = RwSignal::new(None::<(String, String)>);
    let vue = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .paie_compl_lire::<OrganismesDto>("/paie/organismes")
                .await
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || fichier.get().map(|(lien, nom)| view! {
            <p><a href=lien download=nom>"Enregistrer le fichier de virement"</a>" : rien n'est envoyé à la banque."</p>
        })}
        {move || match vue.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des organismes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| vue.refetch())/> }.into_any(),
            Some(Ok(v)) => view! {
                <section class="rhe-section">
                    <h2 class="vs-section-titre">"À payer"</h2>
                    {if v.a_payer.is_empty() {
                        view! { <EtatVide titre="Rien à préparer" message="Aucun calcul validé n'a de somme due non préparée."/> }.into_any()
                    } else {
                        view! { <ul class="rhe-liste">{v.a_payer.into_iter().map(|a| a_payer(a, ecriture)).collect_view()}</ul> }.into_any()
                    }}
                </section>
                <section class="rhe-section">
                    <h2 class="vs-section-titre">"Règlements"</h2>
                    {if v.reglements.is_empty() {
                        view! { <EtatVide titre="Aucun règlement" message="Préparez le premier depuis la liste ci-dessus."/> }.into_any()
                    } else {
                        view! { <ul class="rhe-liste">{v.reglements.into_iter().map(|r| reglement(r, ecriture, fichier)).collect_view()}</ul> }.into_any()
                    }}
                </section>
            }.into_any(),
        }}
    }
}

fn a_payer(a: OrganismeAPayerDto, ecriture: Ecriture) -> impl IntoView {
    let mode = RwSignal::new("prelevement".to_string());
    let (echeance, beneficiaire, reference, iban) = (
        RwSignal::new(String::new()),
        RwSignal::new(libelle_famille(&a.famille).to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let cle = format!("{}-{}", a.calcul_id, a.famille);
    let (calcul_id, famille) = (a.calcul_id, a.famille.clone());
    let preparer = Callback::new(move |_| {
        let famille = famille.clone();
        let (m, e, b, r, i) = (
            mode.get_untracked(),
            echeance.get_untracked(),
            beneficiaire.get_untracked(),
            reference.get_untracked(),
            iban.get_untracked(),
        );
        ecriture.lancer(async move {
            let corps = PreparerReglementBody {
                calcul_id,
                famille,
                mode: m,
                echeance: date_saisie(&e, "Échéance")?,
                beneficiaire: b,
                reference: r,
                iban: (!i.trim().is_empty()).then_some(i),
            };
            session::client()
                .paie_compl_envoyer::<_, ReglementOrganismeDto>("/paie/organismes", &corps)
                .await?;
            Ok("Règlement préparé : une autre personne doit le valider.".to_string())
        });
    });
    view! {
        <li class="rhe-ligne">
            <strong>{format!("{} · {:02}/{} · {}", libelle_famille(&a.famille), a.mois, a.annee, a.employeur)}</strong>
            <span>{if a.montant_centimes == 0 { "montant réservé à la paie".to_string() } else { euros(a.montant_centimes) }}</span>
            <details>
                <summary>"Préparer le règlement"</summary>
                <Selection id=format!("org-mode-{cle}") libelle="Mode" valeur=mode options=vec![
                    ("prelevement".to_string(), "Prélèvement (déclaration sociale)".to_string()),
                    ("virement".to_string(), "Virement".to_string()),
                ]/>
                <ChampTexte id=format!("org-ech-{cle}") libelle="Échéance" valeur=echeance genre="date" requis=true/>
                <ChampTexte id=format!("org-ben-{cle}") libelle="Bénéficiaire" valeur=beneficiaire requis=true/>
                <ChampTexte id=format!("org-ref-{cle}") libelle="Référence du paiement" valeur=reference requis=true/>
                <ChampTexte id=format!("org-iban-{cle}") libelle="IBAN de l'organisme (virement)" valeur=iban/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=preparer>"Préparer"</Bouton>
            </details>
        </li>
    }
}

fn reglement(
    r: ReglementOrganismeDto,
    ecriture: Ecriture,
    fichier: RwSignal<Option<(String, String)>>,
) -> impl IntoView {
    let id = r.id;
    let (mdp, paye, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let etat = r.etat.clone();
    let virement = r.mode == "virement";
    view! {
        <li class="rhe-ligne">
            <strong>{format!("{} · {:02}/{}", libelle_famille(&r.famille), r.mois, r.annee)}</strong>
            <span>{format!("{}, échéance le {}, {}", if r.montant_centimes == 0 { "montant réservé".to_string() } else { euros(r.montant_centimes) }, jour(r.echeance), libelle_etat(&r.etat))}</span>
            <span class="texte-attenue">{format!("{} {}", r.beneficiaire, r.iban_masque.clone().unwrap_or_default())}</span>
            {(etat == "prepare" && !r.prepare_par_moi).then(|| view! {
                <ChampTexte id=format!("org-mdp-{id}") libelle="Votre mot de passe" valeur=mdp genre="password" autocomplete="current-password"/>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let corps = MotDePasseBody { mot_de_passe: mdp.get_untracked() };
                    mdp.set(String::new());
                    ecriture.lancer(async move {
                        session::client().paie_compl_envoyer::<_, ReglementOrganismeDto>(&format!("/paie/organismes/{id}/validation"), &corps).await?;
                        Ok("Règlement validé.".to_string())
                    });
                })>"Valider"</Bouton>
            })}
            {(virement && (etat == "valide" || etat == "paye")).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        let f: FichierNetsDto = session::client().paie_compl_geste(&format!("/paie/organismes/{id}/fichier")).await?;
                        fichier.set(Some((lien_telechargement(&f.contenu, "application/xml"), f.nom)));
                        Ok("Fichier de virement prêt.".to_string())
                    });
                })>"Préparer le fichier"</Bouton>
            })}
            {(etat == "valide").then(|| view! {
                <ChampTexte id=format!("org-paye-{id}") libelle="Payé le" valeur=paye genre="date"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let d = paye.get_untracked();
                    ecriture.lancer(async move {
                        let corps = PayerReglementBody { paye_le: date_saisie(&d, "Date de paiement")? };
                        session::client().paie_compl_envoyer::<_, ReglementOrganismeDto>(&format!("/paie/organismes/{id}/paiement"), &corps).await?;
                        Ok("Paiement constaté.".to_string())
                    });
                })>"Constater le paiement"</Bouton>
            })}
            {(etat == "paye" && r.ecriture_id.is_none()).then(|| view! {
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().paie_compl_geste::<ReglementOrganismeDto>(&format!("/paie/organismes/{id}/ecriture")).await?;
                        Ok("Écriture créée en brouillard.".to_string())
                    });
                })>"Créer l'écriture"</Bouton>
            })}
            {(etat == "prepare" || etat == "valide").then(|| view! {
                <details>
                    <summary>"Annuler"</summary>
                    <ChampTexte id=format!("org-motif-{id}") libelle="Motif" valeur=motif requis=true/>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let corps = MotifAnnulationBody { motif: motif.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().paie_compl_envoyer::<_, ReglementOrganismeDto>(&format!("/paie/organismes/{id}/annulation"), &corps).await?;
                            Ok("Règlement annulé.".to_string())
                        });
                    })>"Confirmer l'annulation"</Bouton>
                </details>
            })}
        </li>
    }
}
