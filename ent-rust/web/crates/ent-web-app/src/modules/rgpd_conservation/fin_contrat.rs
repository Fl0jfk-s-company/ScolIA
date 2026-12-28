//! `/web/rgpd/fin-contrat` : annoncer, vérifier l'export, remettre les archives, approuver à deux. Rien n'est
//! supprimé par cette page.

use ent_web_api::conservation_types::{
    AnnoncerFinContratReq, ArchivesRemisesReq, ConfirmationReq, ConservationMotifReq,
    ExportVerifieReq, FinContratDto, FinContratPageDto,
};
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use super::commun::{liste_etapes, GesteAvecMotif, MotDePasse};
use super::modele::{date_saisie, etapes_fin, le_jour, texte_recevable};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageFinContrat() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let page = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rgpd_fin_contrat().await }
    });
    let moteur = use_droits_moteur();
    let droits = Memo::new(move |_| {
        moteur.with(|m| {
            (
                m.a_etablissement("conservation.fin_contrat.preparer"),
                m.a_etablissement("conservation.fin_contrat.approuver"),
            )
        })
    });
    view! {
        <Title text="Fin de contrat"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Fin de contrat".to_string()
            sous_titre="Rien n'est supprimé par cette page. Elle prépare, et demande deux accords.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || match page.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement de la fin de contrat…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| page.refetch())/>
            }.into_any(),
            Some(Ok(p)) => {
                let (preparer, approuver) = droits.get();
                view! { <Contenu p=p preparer=preparer approuver=approuver ecriture=ecriture/> }.into_any()
            }
        }}
    }
}

#[component]
fn Contenu(
    p: FinContratPageDto,
    preparer: bool,
    approuver: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let etapes = etapes_fin(p.en_cours.as_ref());
    let blocages = p.blocages;
    view! {
        {(!blocages.is_empty()).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Ce qui empêche la suppression aujourd'hui".to_string()>
                <ul>{blocages.into_iter().map(|b| view! { <li>{b}</li> }).collect_view()}</ul>
            </Alerte>
        })}
        <section class="classe-section" aria-labelledby="fin-etapes">
            <h2 id="fin-etapes">"Étapes"</h2>
            {liste_etapes(etapes)}
        </section>
        {match p.en_cours {
            None if preparer => view! { <Annonce ecriture=ecriture/> }.into_any(),
            None => view! { <p>"Aucune fin de contrat en cours."</p> }.into_any(),
            Some(f) => view! {
                <EnCours f=f preparer=preparer approuver=approuver ecriture=ecriture/>
            }.into_any(),
        }}
    }
}

#[component]
fn Annonce(ecriture: Ecriture) -> impl IntoView {
    let fin = RwSignal::new(String::new());
    let suppression = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(contrat_termine_le), Some(suppression_prevue_le)) = (
            date_saisie(&fin.get_untracked()),
            date_saisie(&suppression.get_untracked()),
        ) else {
            return ecriture.erreur.set(Some("Donnez les deux dates.".into()));
        };
        if suppression_prevue_le < contrat_termine_le {
            return ecriture.erreur.set(Some(
                "La suppression ne peut pas venir avant la fin du contrat.".into(),
            ));
        }
        let b = AnnoncerFinContratReq {
            contrat_termine_le,
            suppression_prevue_le,
        };
        ecriture.lancer(async move {
            session::client().rgpd_fin_contrat_annoncer(&b).await?;
            Ok("Fin de contrat annoncée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="fin-annonce">
            <h2 id="fin-annonce">"Annoncer la fin du contrat"</h2>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <ChampTexte id="fin-date" libelle="Le contrat se termine le" valeur=fin genre="date" requis=true/>
                <ChampTexte id="fin-suppression" libelle="Suppression prévue le" valeur=suppression genre="date" requis=true/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Annoncer"</Bouton>
                </div>
            </form>
        </section>
    }
}

#[component]
fn EnCours(f: FinContratDto, preparer: bool, approuver: bool, ecriture: Ecriture) -> impl IntoView {
    let approuvee = f.etat == "suppression_approuvee";
    let export = preparer && !f.export_verifie;
    let archives = preparer && f.export_verifie && !f.archives_remises;
    // L'accord ne demande que l'export vérifié ; les archives peuvent être remises avant ou après.
    let accord = approuver && f.export_verifie && !approuvee && !f.approuve_par_moi;
    view! {
        <section class="classe-section" aria-labelledby="fin-dates">
            <h2 id="fin-dates">"Dates"</h2>
            <p>{format!("Le contrat se termine le {}.", le_jour(f.contrat_termine_le))}</p>
            <p>{format!("Suppression prévue le {}.", le_jour(f.suppression_prevue_le))}</p>
            <p>{format!("Accords reçus : {} sur 2.", f.approbations)}</p>
            {f.approuve_par_moi.then(|| view! { <p>"Vous avez donné votre accord."</p> })}
        </section>
        {approuvee.then(|| view! {
            <Alerte niveau=Niveau::Info
                titre="La suppression est approuvée. Elle aura lieu à la date prévue, si plus rien ne l'empêche.".to_string()/>
        })}
        {export.then(|| view! { <Export ecriture=ecriture/> })}
        {archives.then(|| view! { <Archives ecriture=ecriture/> })}
        {accord.then(|| view! { <Accord ecriture=ecriture/> })}
        {preparer.then(|| view! {
            <GesteAvecMotif id="fin-annulation" titre="Annuler la fin de contrat" ecriture=ecriture
                on_valider=Callback::new(move |motif: String| ecriture.lancer(async move {
                    session::client()
                        .rgpd_fin_contrat_annuler(&ConservationMotifReq { motif })
                        .await?;
                    Ok("Fin de contrat annulée.".to_string())
                }))/>
        })}
    }
}

#[component]
fn Export(ecriture: Ecriture) -> impl IntoView {
    let reference = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(reference) = texte_recevable(&reference.get_untracked(), 2, 200) else {
            return ecriture
                .erreur
                .set(Some("Donnez la référence de l'export.".into()));
        };
        ecriture.lancer(async move {
            session::client()
                .rgpd_fin_contrat_export(&ExportVerifieReq { reference })
                .await?;
            Ok("Export vérifié.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="fin-export">
            <h2 id="fin-export">"Vérifier l'export"</h2>
            <p>"Vérifiez que vous avez bien reçu et pu ouvrir vos données."</p>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <ChampTexte id="fin-export-reference" libelle="Référence de l'export" valeur=reference requis=true/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"J'ai vérifié l'export"</Bouton>
                </div>
            </form>
        </section>
    }
}

#[component]
fn Archives(ecriture: Ecriture) -> impl IntoView {
    let qui = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(remises_a) = texte_recevable(&qui.get_untracked(), 2, 200) else {
            return ecriture
                .erreur
                .set(Some("Dites à qui les archives sont remises.".into()));
        };
        let Some(le) = date_saisie(&date.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Donnez la date de remise.".into()));
        };
        ecriture.lancer(async move {
            session::client()
                .rgpd_fin_contrat_archives(&ArchivesRemisesReq { remises_a, le })
                .await?;
            Ok("Remise des archives notée.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="fin-archives">
            <h2 id="fin-archives">"Remettre les archives"</h2>
            <p><a href="/web/rgpd/archives">"Préparer les versements"</a></p>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <ChampTexte id="fin-archives-qui" libelle="Remises à" valeur=qui requis=true/>
                <ChampTexte id="fin-archives-date" libelle="Le" valeur=date genre="date" requis=true/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours>
                        "Noter la remise"
                    </Bouton>
                </div>
            </form>
        </section>
    }
}

#[component]
fn Accord(ecriture: Ecriture) -> impl IntoView {
    let secret = RwSignal::new(String::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let confirmation = secret.get_untracked();
        if confirmation.is_empty() {
            return ecriture
                .erreur
                .set(Some("Saisissez votre mot de passe.".into()));
        }
        ecriture.lancer(async move {
            session::client()
                .rgpd_fin_contrat_approuver(&ConfirmationReq { confirmation })
                .await?;
            secret.set(String::new());
            Ok("Accord enregistré.".to_string())
        });
    };
    view! {
        <section class="classe-section" aria-labelledby="fin-accord">
            <h2 id="fin-accord">"Donner votre accord"</h2>
            <p>"Avec deux accords, les données de l'établissement seront supprimées à la date prévue."</p>
            <form class="rgpd-formulaire" novalidate on:submit=envoyer>
                <MotDePasse id="fin-secret" champ=secret/>
                <div class="rgpd-carte__actions">
                    <Bouton soumettre=true variante=Variante::Danger en_cours=ecriture.en_cours>
                        "Approuver la suppression"
                    </Bouton>
                </div>
            </form>
        </section>
    }
}
