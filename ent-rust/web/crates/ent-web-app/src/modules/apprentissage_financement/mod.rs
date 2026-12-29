//! `/web/apprentissage/financement` : l'établissement CFA finance ses contrats (barèmes, prise en charge, factures, certificats),
//! prépare le récapitulatif à l'employeur, suit les apprentis sans employeur et les réclamations, et tire ses exports de travail.
//! Le serveur juge les droits et toutes les règles.

mod modele;
mod suivi;

use ent_web_api::{ApiError, ContratSuiviApi, FactureCfaApi};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use self::modele::{heures, libelle_rang, libelle_statut, pourcentages};
use crate::modules::apprentissage_suivi::date_saisie;
use crate::modules::bourses::modele::{centimes_borne, euros};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::aujourdhui;

pub const ADRESSE_APPRENTISSAGE_FINANCEMENT: &str = "/web/apprentissage/financement";

const MONTANT_MAX: i64 = 100_000_000;

fn montant(saisie: &str) -> Result<i64, String> {
    centimes_borne(saisie, MONTANT_MAX)
        .map_err(|_| "Montant en euros, par exemple 8000 ou 8000,50.".to_string())
}

/// Télécharge un fichier rendu par le serveur.
pub(super) fn telecharger(
    ecr: Ecriture,
    nom: String,
    mime: &'static str,
    futur: impl std::future::Future<Output = Result<Vec<u8>, ApiError>> + 'static,
) {
    ecr.lancer(async move {
        let octets = futur.await?;
        enregistrer_telechargement(&nom, mime, &octets).map_err(ApiError::Invalide)?;
        Ok(format!("Fichier téléchargé : {nom}."))
    });
}

#[component]
pub fn PageApprentissageFinancement() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Financement du CFA"/>
        <EnTetePage
            surtitre="Apprentissage".to_string()
            titre="Financement et suivi du CFA".to_string()
            sous_titre="Barèmes, factures à l'OPCO, certificats de réalisation, récapitulatif à l'employeur et exports.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Factures/><Baremes/><Contrats/><suivi::Reclamations/><suivi::SansEmployeur/><suivi::CentreEmployeur/><suivi::Exports/> }.into_any(),
        }}
    }
}

/// Ce qui est à facturer (d'un geste) et les factures émises.
#[component]
fn Factures() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ApiError>((c.cfa_a_facturer().await?, c.cfa_factures().await?))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cfa-fact">
            <h2 id="cfa-fact" class="vs-section-titre">"Factures"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès au financement du CFA."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((a_facturer, factures))) => {
                    let total: i64 = a_facturer.iter().map(|e| e.montant_centimes).sum();
                    let n = a_facturer.len();
                    view! {
                        {(n > 0).then(|| view! {
                            <p>{format!("{n} échéance(s) arrivée(s) à date, pour {}.", euros(total))}</p>
                            <ul>{a_facturer.into_iter().map(|e| {
                                let id = e.id;
                                let limite = e.limite_le.map(|d| format!(", à demander avant le {d}")).unwrap_or_default();
                                view! { <li>{format!("{} — {} (depuis le {}{limite})", e.apprenti, euros(e.montant_centimes), e.exigible_le)}" "
                                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer(async move {
                                        session::client().cfa_facturer(id).await?;
                                        Ok("Facture émise.".to_string())
                                    }))>"Facturer"</Bouton></li> }
                            }).collect_view()}</ul>
                            <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer_unique(
                                "La facturation a peut-être abouti : vérifiez la liste avant de recommencer.",
                                async move {
                                    let r = session::client().cfa_facturer_tout().await?;
                                    let raison = r.retenues.first().map(|x| format!(" Retenue(s) : {} ({}).", r.retenues.len(), x.raison)).unwrap_or_default();
                                    Ok(format!("{} facture(s) émise(s).{raison}", r.emises))
                                }))>"Tout facturer"</Bouton></div>
                        })}
                        {if factures.is_empty() {
                            view! { <EtatVide titre="Aucune facture" message="Aucune facture n'a encore été émise."/> }.into_any()
                        } else {
                            factures.into_iter().map(|f| view! { <UneFacture facture=f ecriture=ecr/> }).collect_view().into_any()
                        }}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn UneFacture(facture: FactureCfaApi, ecriture: Ecriture) -> impl IntoView {
    let id = facture.id;
    let numero = facture.numero.clone();
    let reste = facture.montant_centimes - facture.encaisse_centimes;
    let saisie = RwSignal::new(if reste > 0 {
        format!("{},{:02}", reste / 100, reste % 100)
    } else {
        String::new()
    });
    let motif = RwSignal::new(String::new());
    let le = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    let encaisser = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match montant(&saisie.get_untracked())
            .and_then(|m| Ok((m, date_saisie(&le.get_untracked())?)))
        {
            Ok((m, jour)) => {
                erreur.set(None);
                ecriture.lancer_unique(
                    "L'encaissement a peut-être été enregistré : vérifiez avant de recommencer.",
                    async move {
                        session::client()
                            .cfa_suivi(id, "encaissement", jour, Some(m), None)
                            .await?;
                        Ok("Encaissement enregistré.".to_string())
                    },
                );
            }
            Err(e) => erreur.set(Some(e)),
        }
    };
    let ouverte = facture.montant_centimes > 0;
    let encaisse = facture.encaisse_centimes;
    let a_encaisser = reste > 0;
    let rejetee = facture.statut == "rejetee";
    view! {
        <article class="pile carte">
            <h3>{format!("{} — {}", facture.numero, facture.apprenti)}</h3>
            <p>{format!("{} à {}, émise le {} : {}.", euros(facture.montant_centimes),
                if facture.destinataire == "employeur" { "l'employeur" } else { "l'OPCO" }, facture.emise_le, libelle_statut(&facture.statut))}</p>
            <div class="fgc-actions"><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                telecharger(ecriture, format!("{numero}.pdf"), "application/pdf", async move { session::client().cfa_facture_pdf(id).await })
            })>"Télécharger le PDF"</Bouton></div>
            {ouverte.then(|| view! {
                <details>
                    <summary>"Règlement, rejet ou correction"</summary>
                    {a_encaisser.then(|| view! {
                        <form class="fgc-formulaire" on:submit=encaisser novalidate=true>
                            <ChampTexte id=format!("fa-m-{id}") libelle="Montant reçu (€)" valeur=saisie inputmode="decimal"/>
                            <ChampTexte id=format!("fa-d-{id}") libelle="Date du règlement" valeur=le aide="AAAA-MM-JJ"/>
                            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                            <div class="fgc-actions"><Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer le règlement"</Bouton></div>
                        </form>
                    })}
                    <ChampTexte id=format!("fa-r-{id}") libelle="Motif du rejet ou de la correction" valeur=motif/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            ecriture.lancer(async move {
                                session::client().cfa_suivi(id, "rejet", aujourdhui(), None, Some(m.trim())).await?;
                                Ok("Rejet noté.".to_string())
                            });
                        })>"Noter le rejet"</Bouton>
                        {(encaisse > 0).then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let m = motif.get_untracked();
                            ecriture.lancer(async move {
                                session::client().cfa_suivi(id, "encaissement_annule", aujourdhui(), Some(encaisse), Some(m.trim())).await?;
                                Ok("Règlement annulé : saisissez le bon.".to_string())
                            });
                        })>"Annuler le règlement saisi"</Bouton> })}
                        {rejetee.then(|| view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cfa_suivi(id, "rejet_traite", aujourdhui(), None, None).await?;
                                Ok("Rejet traité.".to_string())
                            });
                        })>"Marquer le rejet traité"</Bouton> })}
                    </div>
                </details>
            })}
        </article>
    }
}

/// Barèmes saisis par l'établissement et réglage du financement.
#[component]
fn Baremes() -> impl IntoView {
    let donnees = LocalResource::new(|| async {
        let c = session::client();
        Ok::<_, ApiError>((c.cfa_baremes().await?, c.cfa_reglage().await?))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="fgc-section" aria-labelledby="cfa-bar">
            <h2 id="cfa-bar" class="vs-section-titre">"Barèmes et réglage"</h2>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Barèmes réservés à la gestion du CFA."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok((baremes, reglage))) => view! {
                    <ul>{baremes.into_iter().map(|b| view! { <li>{format!("{}{} : {} par an, du {}{}", b.diplome_code,
                        if b.branche_code.is_empty() { String::new() } else { format!(" (branche {})", b.branche_code) },
                        euros(b.montant_annuel_centimes), b.du, b.au.map(|a| format!(" au {a}")).unwrap_or_default())}</li> }).collect_view()}</ul>
                    <FormBareme ecriture=ecr/>
                    <FormReglage reglage=reglage ecriture=ecr/>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormBareme(ecriture: Ecriture) -> impl IntoView {
    let diplome = RwSignal::new(String::new());
    let branche = RwSignal::new(String::new());
    let saisie = RwSignal::new(String::new());
    let du = RwSignal::new(aujourdhui().to_string());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (m, d) = match (
            montant(&saisie.get_untracked()),
            date_saisie(&du.get_untracked()),
        ) {
            (Ok(m), Ok(d)) => (m, d),
            (Err(e), _) | (_, Err(e)) => return erreur.set(Some(e)),
        };
        erreur.set(None);
        let (di, b, r) = (
            diplome.get_untracked(),
            branche.get_untracked(),
            reference.get_untracked(),
        );
        ecriture.lancer(async move {
            session::client()
                .cfa_bareme_enregistrer(di.trim(), b.trim(), m, d, &r)
                .await?;
            Ok("Barème enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Saisir un barème (niveau de prise en charge)"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ba-d" libelle="Code du diplôme" valeur=diplome requis=true aide="Le même que sur les contrats."/>
                <ChampTexte id="ba-b" libelle="Branche" valeur=branche aide="Facultatif."/>
                <ChampTexte id="ba-m" libelle="Montant annuel (€)" valeur=saisie inputmode="decimal" requis=true/>
                <ChampTexte id="ba-du" libelle="Applicable à partir du" valeur=du aide="AAAA-MM-JJ" requis=true/>
                <ChampTexte id="ba-r" libelle="Référence de publication" valeur=reference aide="Facultatif."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer le barème"</Bouton></div>
            </form>
        </details>
    }
}

#[component]
fn FormReglage(reglage: ent_web_api::ReglageFinancementApi, ecriture: Ecriture) -> impl IntoView {
    let p = reglage.pourcentages;
    let parts = RwSignal::new(format!("{} {} {} {}", p[0], p[1], p[2], p[3]));
    let mois2 = RwSignal::new(reglage.mois[0].to_string());
    let mois3 = RwSignal::new(reglage.mois[1].to_string());
    let journee = RwSignal::new(reglage.minutes_par_jour.to_string());
    let delai = RwSignal::new(reglage.delai_recap_heures.to_string());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let pc = match pourcentages(&parts.get_untracked()) {
            Ok(p) => p,
            Err(e) => return erreur.set(Some(e)),
        };
        let (Ok(a), Ok(b), Ok(j), Ok(d)) = (
            mois2.get_untracked().trim().parse(),
            mois3.get_untracked().trim().parse(),
            journee.get_untracked().trim().parse(),
            delai.get_untracked().trim().parse(),
        ) else {
            return erreur.set(Some("Des nombres entiers sont attendus.".to_string()));
        };
        erreur.set(None);
        let r = ent_web_api::ReglageFinancementApi {
            minutes_par_jour: j,
            pourcentages: pc,
            mois: [a, b],
            delai_recap_heures: d,
        };
        ecriture.lancer(async move {
            session::client().cfa_reglage_enregistrer(&r).await?;
            Ok("Réglage enregistré.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Réglage du financement et du récapitulatif"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="rg-p" libelle="Échéances de chaque année (%)" valeur=parts aide="Quatre nombres totalisant 100."/>
                <ChampTexte id="rg-2" libelle="2e échéance après (mois)" valeur=mois2 inputmode="numeric"/>
                <ChampTexte id="rg-3" libelle="3e échéance après (mois)" valeur=mois3 inputmode="numeric"/>
                <ChampTexte id="rg-j" libelle="Durée d'une journée en centre (minutes)" valeur=journee inputmode="numeric"/>
                <ChampTexte id="rg-d" libelle="Délai d'aperçu par l'apprenti avant envoi à l'employeur (heures)" valeur=delai inputmode="numeric"/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer le réglage"</Bouton></div>
            </form>
        </details>
    }
}

/// Un contrat à la fois : financement, certificat et récapitulatif à l'employeur.
#[component]
fn Contrats() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().apprentissage_contrats().await });
    let choisi = RwSignal::new(String::new());
    view! {
        <section class="fgc-section" aria-labelledby="cfa-ct">
            <h2 id="cfa-ct" class="vs-section-titre">"Par contrat"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux contrats d'apprentissage."/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun contrat" message="Aucun contrat d'apprentissage n'est enregistré."/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir un contrat…".to_string())];
                    options.extend(l.iter().map(|c: &ContratSuiviApi| (c.id.to_string(), format!("{} {} — {}", c.prenom, c.nom, c.diplome_code))));
                    view! { <Selection id="cfa-choix" libelle="Contrat" valeur=choisi options=options/> }.into_any()
                }
            }}
            {move || Uuid::parse_str(&choisi.get()).ok().map(|id| view! { <Dossier contrat=id/><suivi::Recaps contrat=id/><suivi::SuiviEmployeur contrat=id/> })}
        </section>
    }
}

#[component]
fn Dossier(contrat: Uuid) -> impl IntoView {
    let examen = RwSignal::new(String::new());
    let depart = RwSignal::new(String::new());
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let dossier = match c.cfa_dossier(contrat).await {
            Ok(d) => Some(d),
            Err(ApiError::Introuvable(_)) => None,
            Err(e) => return Err(e),
        };
        // Le formulaire repart de ce qui est enregistré : noter le départ n'efface pas la date de l'épreuve.
        if let Some(m) = dossier.as_ref().and_then(|d| d.maintien) {
            let texte = |j: Option<chrono::NaiveDate>| j.map(|j| j.to_string()).unwrap_or_default();
            examen.set(texte(m.date_examen));
            depart.set(texte(m.fin_constatee));
        }
        Ok::<_, ApiError>((dossier, c.cfa_certificats(contrat).await?))
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let branche = RwSignal::new(String::new());
    let participation = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(aujourdhui().to_string());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <RetourEcriture ecriture=ecr/>
        <div class="fgc-actions"><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
            telecharger(ecr, "attestation-presence.pdf".to_string(), "application/pdf", async move { session::client().cfa_attestation_presence(contrat).await })
        })>"Attestation de présence en entreprise (à signer par l'employeur)"</Bouton></div>
        <details>
            <summary>"Contrat rompu : maintenir l'apprenti en formation (6 mois au plus)"</summary>
            <ChampTexte id="mt-e" libelle="Date de la dernière épreuve" valeur=examen aide="Facultatif, AAAA-MM-JJ."/>
            <ChampTexte id="mt-d" libelle="Départ de la formation" valeur=depart aide="Facultatif, AAAA-MM-JJ."/>
            <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                let lire = |s: String| if s.trim().is_empty() { Ok(None) } else { date_saisie(&s).map(Some) };
                match (lire(examen.get_untracked()), lire(depart.get_untracked())) {
                    (Ok(e), Ok(d)) => {
                        erreur.set(None);
                        ecr.lancer(async move {
                            session::client().cfa_maintien(contrat, e, d).await?;
                            Ok("Maintien enregistré, financement recalculé.".to_string())
                        });
                    }
                    (Err(m), _) | (_, Err(m)) => erreur.set(Some(m)),
                }
            })>"Enregistrer le maintien"</Bouton></div>
        </details>
        {move || match donnees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! { <Alerte niveau=Niveau::Info titre="Financement réservé à la gestion du CFA."/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((dossier, certificats))) => view! {
                {match dossier {
                    None => view! {
                        <ChampTexte id="pc-b" libelle="Branche du barème" valeur=branche aide="Vide si le barème n'en précise pas."/>
                        <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                            let b = branche.get_untracked();
                            ecr.lancer(async move {
                                session::client().cfa_prendre_en_charge(contrat, b.trim()).await?;
                                Ok("Prise en charge calculée.".to_string())
                            });
                        })>"Calculer la prise en charge"</Bouton></div>
                    }.into_any(),
                    Some(d) => view! {
                        <p>{format!("{} par an, {} dus sur le contrat.", euros(d.montant_annuel_centimes), euros(d.total_du_centimes))}</p>
                        {d.maintien.map(|m| view! { <p>{match m.jusqu_au {
                            Some(j) => format!("Maintenu en formation après la rupture, jusqu'au {j}."),
                            None => "Maintien en formation terminé dès la rupture.".to_string(),
                        }}</p> })}
                        {d.a_recalculer.then(|| view! {
                            <Alerte niveau=Niveau::Avertissement titre="Le contrat a changé : recalculez avant de facturer."/>
                            <div class="fgc-actions"><Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer(async move {
                                session::client().cfa_recalculer(contrat).await?;
                                Ok("Échéancier recalculé.".to_string())
                            }))>"Recalculer"</Bouton></div>
                        })}
                        <ul>{d.echeances.into_iter().filter(|e| !e.annulee).map(|e| view! {
                            <li>{format!("Année {} — {} : {} le {}{}", e.annee, libelle_rang(e.rang), euros(e.montant_centimes), e.exigible_le,
                                if e.facture_id.is_some() { " (facturée)" } else { "" })}</li>
                        }).collect_view()}</ul>
                        <ChampTexte id="pa-m" libelle="Participation de l'employeur à facturer (€)" valeur=participation inputmode="decimal"/>
                        <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                            match montant(&participation.get_untracked()) {
                                Ok(m) => {
                                    erreur.set(None);
                                    ecr.lancer_unique("La participation a peut-être été ajoutée : vérifiez avant de recommencer.", async move {
                                        session::client().cfa_participation(contrat, m).await?;
                                        Ok("Participation ajoutée aux échéances à facturer.".to_string())
                                    });
                                }
                                Err(e) => erreur.set(Some(e)),
                            }
                        })>"Ajouter la participation"</Bouton></div>
                    }.into_any(),
                }}
                <h3>"Certificats de réalisation"</h3>
                <ul>{certificats.into_iter().map(|c| {
                    let id = c.id;
                    view! { <li>{format!("Du {} au {} : {} réalisées sur {} prévues.", c.du, c.au, heures(c.minutes_realisees), heures(c.minutes_prevues))}" "
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            telecharger(ecr, "certificat-de-realisation.pdf".to_string(), "application/pdf", async move { session::client().cfa_certificat_pdf(id).await })
                        })>"PDF"</Bouton></li> }
                }).collect_view()}</ul>
                <ChampTexte id="ce-du" libelle="Certifier du" valeur=du aide="AAAA-MM-JJ"/>
                <ChampTexte id="ce-au" libelle="au" valeur=au aide="AAAA-MM-JJ"/>
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| {
                    match (date_saisie(&du.get_untracked()), date_saisie(&au.get_untracked())) {
                        (Ok(d), Ok(a)) => {
                            erreur.set(None);
                            ecr.lancer(async move {
                                session::client().cfa_certifier(contrat, d, a).await?;
                                Ok("Certificat signé : les heures sont figées.".to_string())
                            });
                        }
                        (Err(e), _) | (_, Err(e)) => erreur.set(Some(e)),
                    }
                })>"Signer le certificat"</Bouton></div>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            }.into_any(),
        }}
    }
}
